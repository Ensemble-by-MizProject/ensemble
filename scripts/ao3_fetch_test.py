#!/usr/bin/env python3
"""Diagnostic tool for Ensemble's AO3 "fetch my works / work skins" feature.

Standard library only (tkinter + urllib). Pastes a cookie + username, then
reports exactly what AO3 answered at each step: HTTP status, final URL after
redirects, and whether the page looked like a login wall, Cloudflare
challenge, or rate limit. The Rust client currently treats all of those as
"zero works found", which is why the failure is silent.
"""
import gzip
import html
import json
import os
import re
import threading
import socket
import time
import tkinter as tk
import urllib.error
import urllib.parse
import urllib.request
from tkinter import filedialog, messagebox, scrolledtext, ttk

BASE = "https://archiveofourown.org"
UA = ("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) "
      "Chrome/120.0.0.0 Safari/537.36 Ensemble/1.3.0")
MIN_GAP = 10.0  # seconds between requests; AO3 rate-limits aggressively


class Ao3Error(Exception):
    pass


class Ao3Transient(Ao3Error):
    """Overload/rate-limit/timeout: worth retrying after a pause."""


def normalize_cookie(raw: str) -> str:
    """Accept a bare session value, 'name=value; ...' or a copied Cookie header."""
    raw = raw.strip().strip('"').strip()
    if raw.lower().startswith("cookie:"):
        raw = raw[7:].strip()
    if "=" not in raw:
        return f"_otwarchive_session={raw}" if raw else ""
    return raw


def merge_cf_clearance(cookie: str, cf: str) -> str:
    """Append the browser-issued cf_clearance value unless the cookie already has one."""
    cf = cf.strip().strip('"').strip()
    if cf.lower().startswith("cf_clearance="):
        cf = cf.split("=", 1)[1]
    if not cf or "cf_clearance=" in cookie:
        return cookie
    return f"{cookie}; cf_clearance={cf}" if cookie else f"cf_clearance={cf}"


class Fetcher:
    def __init__(self, cookie, username, log, cf_clearance=""):
        self.cookie = merge_cf_clearance(normalize_cookie(cookie), cf_clearance)
        self.username = username.strip()
        self.log = log
        self.timeout = 90
        self._last = 0.0

    def get(self, path_or_url, attempts=4):
        delay = 20
        for n in range(1, attempts + 1):
            try:
                return self._get_once(path_or_url)
            except Ao3Transient as e:
                if n == attempts:
                    raise
                self.log(f"  transient failure ({e}); retry {n}/{attempts - 1} in {delay}s")
                time.sleep(delay)
                delay = min(delay * 2, 120)

    def _get_once(self, path_or_url):
        url = path_or_url if path_or_url.startswith("http") else BASE + path_or_url
        wait = MIN_GAP - (time.time() - self._last)
        if wait > 0:
            self.log(f"  (waiting {wait:.1f}s to respect AO3 rate limit)")
            time.sleep(wait)
        self._last = time.time()
        req = urllib.request.Request(url, headers={
            "User-Agent": UA,
            "Accept": "text/html,application/xhtml+xml",
            "Accept-Language": "en-US,en;q=0.9",
            "Accept-Encoding": "gzip",
            **({"Cookie": self.cookie} if self.cookie else {}),
        })
        self.log(f"GET {url}")
        try:
            resp = urllib.request.urlopen(req, timeout=self.timeout)
            status, final, hdrs, body = resp.status, resp.url, resp.headers, resp.read()
        except urllib.error.HTTPError as e:
            status, final, hdrs, body = e.code, e.url, e.headers, e.read()
        except (TimeoutError, socket.timeout):
            raise Ao3Transient(f"Timed out after {self.timeout}s waiting for AO3. Use 'Diagnose "
                           "connection' to see whether the cookies cause the stall.")
        except urllib.error.URLError as e:
            raise Ao3Error(f"Network error: {e.reason}")
        if hdrs.get("Content-Encoding") == "gzip":
            body = gzip.decompress(body)
        text = body.decode("utf-8", "replace")
        tm = re.search(r"<title[^>]*>(.*?)</title>", text, re.S | re.I)
        title = re.sub(r"\s+", " ", tm.group(1)).strip()[:90] if tm else "(no <title>)"
        self.log(f"  -> HTTP {status}, {len(text)} bytes, final URL: {final}")
        self.log(f"  page title: {title}")
        self._dump(url, text)
        self._diagnose(status, final, hdrs, text)
        return text

    def _dump(self, url, text):
        d = os.path.join(os.path.dirname(os.path.abspath(__file__)), "debug_responses")
        os.makedirs(d, exist_ok=True)
        name = re.sub(r"[^A-Za-z0-9]+", "_", url.replace(BASE, ""))[:60] or "home"
        path = os.path.join(d, f"{int(time.time())}_{name}.html")
        with open(path, "w", encoding="utf-8") as fh:
            fh.write(text)
        self.log(f"  saved raw response: {path}")

    def _diagnose(self, status, final, hdrs, text):
        low = text.lower()
        tm = re.search(r"<title[^>]*>(.*?)</title>", text, re.S | re.I)
        title = tm.group(1).lower() if tm else ""
        if ("archive of our own" not in title and
                ("waiting room" in low or "you are now in line" in low
                 or "waiting room" in title)):
            raise Ao3Error("AO3 is serving the Cloudflare Waiting Room / queue page. Open AO3 in "
                           "your browser, wait until you are through the queue, then recopy ALL "
                           "cookies (including __cfwaitingroom) and retry from the same network.")
        if status == 429 or "retry later" in low:
            ra = hdrs.get("Retry-After", "?")
            raise Ao3Transient(f"rate limited (HTTP {status}, Retry-After {ra}): {text[:120].strip()}")
        if (status in (500, 502, 503, 504) or "responding too slowly" in low) \
                and "just a moment" not in low and "cf-chl" not in low:
            raise Ao3Transient(f"AO3 overloaded (HTTP {status})")
        if status in (403, 503) and ("cloudflare" in low or "just a moment" in low
                                      or "cf-chl" in low):
            raise Ao3Error("Cloudflare challenge blocked the request. Cookies alone are not "
                           "enough: fill the cf_clearance field (fresh, from a browser that just "
                           "loaded AO3) and set the User-Agent field to that browser's exact UA.")
        if "/users/login" in final or 'id="new_user"' in low:
            raise Ao3Error("Redirected to the login page: the session cookie is expired or "
                           "was not accepted. Log in again and recopy it.")
        if "lost cookie home" in low:
            raise Ao3Error("AO3 says 'Lost Cookie Home': cookie rejected.")
        if status == 404:
            raise Ao3Error(f"404 Not Found. Check the username spelling (got '{self.username}').")
        if status >= 400:
            raise Ao3Error(f"HTTP {status} from AO3.")

    # ---- checks -------------------------------------------------------
    def probe(self, label, cookie):
        """Time one GET of the home page with the given cookie header."""
        saved, self.cookie = self.cookie, cookie
        t = time.time()
        try:
            self.get("/")
            self.log(f"[{label}] OK in {time.time() - t:.1f}s")
            return True
        except Ao3Error as e:
            self.log(f"[{label}] FAILED after {time.time() - t:.1f}s: {e}")
            return False
        finally:
            self.cookie = saved

    def detect_user(self):
        page = self.get("/")
        m = (re.search(r'id="greeting".*?href="/users/([^/"]+)"', page, re.S)
             or re.search(r'href="/users/([^/"]+)/(?:profile|preferences)"', page))
        if not m:
            raise Ao3Error("Fetched the home page but found no logged-in greeting. "
                           "The cookie is not authenticating.")
        return urllib.parse.unquote(m.group(1))

    def u(self):
        return urllib.parse.quote(self.username, safe="")

    def works(self, include_drafts, max_pages=20):
        out = []
        paths = [f"/users/{self.u()}/works"]
        if include_drafts:
            paths.append(f"/users/{self.u()}/drafts")
        for base in paths:
            is_draft = base.endswith("/drafts")
            for page in range(1, max_pages + 1):
                text = self.get(f"{base}?page={page}")
                items = parse_works(text)
                self.log(f"  parsed {len(items)} work(s) on page {page}")
                for w in items:
                    w["draft"] = is_draft
                out.extend(items)
                if not items or 'rel="next"' not in text:
                    break
        return out

    def skins(self):
        found = {}
        for kind in ("WorkSkin", "Skin"):
            text = self.get(f"/users/{self.u()}/skins?skin_type={kind}")
            for sid, title in parse_skins(text):
                found.setdefault(sid, {"id": sid, "title": title,
                                       "kind": "work" if kind == "WorkSkin" else "site"})
            self.log(f"  {kind}: {sum(1 for s in found.values() if s['kind'] == kind[:4].lower())} total so far")
        return list(found.values())

    def skin_css(self, sid):
        text = self.get(f"/skins/{sid}")
        m = (re.search(r'<textarea[^>]*id="skin_css"[^>]*>(.*?)</textarea>', text, re.S)
             or re.search(r'<textarea[^>]*name="skin\[css\]"[^>]*>(.*?)</textarea>', text, re.S)
             or re.search(r'<pre[^>]*>(.*?)</pre>', text, re.S))
        if m:
            return html.unescape(m.group(1)).strip()
        # Read-only view of a skin: CSS shown in a code block / blockquote
        m = re.search(r'<(?:code|blockquote)[^>]*>(.*?)</(?:code|blockquote)>', text, re.S)
        return html.unescape(re.sub(r"<[^>]+>", "", m.group(1))).strip() if m else ""

    def edit_skin_css(self, sid):
        return html.unescape(self._edit_textarea(f"/skins/{sid}/edit"))

    def _edit_textarea(self, path):
        text = self.get(path)
        m = re.search(r'<textarea[^>]*id="skin_css"[^>]*>(.*?)</textarea>', text, re.S)
        return m.group(1).strip() if m else ""


def parse_works(text):
    works = []
    parts = re.split(r'(?=<li[^>]+id="work_\d+")', text)
    for p in parts:
        m = re.match(r'<li[^>]+id="work_(\d+)"', p)
        if not m:
            continue
        t = re.search(r'<h4[^>]*class="heading"[^>]*>\s*<a href="/works/\d+"[^>]*>(.*?)</a>', p, re.S)
        w = re.search(r'<dd class="words">([\d,]*)</dd>', p)
        c = re.search(r'<dd class="chapters">(.*?)</dd>', p, re.S)
        fan = re.findall(r'<h5 class="fandoms heading">.*?</h5>', p, re.S)
        fandoms = re.findall(r'<a[^>]*class="tag"[^>]*>(.*?)</a>', fan[0]) if fan else []
        works.append({
            "id": int(m.group(1)),
            "title": html.unescape(re.sub(r"<[^>]+>", "", t.group(1))).strip() if t else "(untitled)",
            "words": (w.group(1) if w else "") or "0",
            "chapters": re.sub(r"<[^>]+>", "", c.group(1)).strip() if c else "",
            "fandoms": [html.unescape(x) for x in fandoms],
        })
    return works


def parse_skins(text):
    out, seen = [], set()
    for m in re.finditer(r'<a[^>]+href="/skins/(\d+)"[^>]*>([^<]+)</a>', text):
        sid = int(m.group(1))
        title = html.unescape(m.group(2)).strip()
        if sid in seen or title.lower() in ("preview", "use", "edit", "delete", "view"):
            continue
        seen.add(sid)
        out.append((sid, title))
    return out


class App(tk.Tk):
    def __init__(self):
        super().__init__()
        self.title("Ensemble AO3 Fetch Tester")
        self.geometry("980x700")
        self.minsize(820, 560)
        self.results = {"works": [], "skins": []}
        self.cookie_v = tk.StringVar()
        self.user_v = tk.StringVar()
        self.cf_v = tk.StringVar()
        self.ua_v = tk.StringVar(value=UA)
        self.drafts_v = tk.BooleanVar(value=True)
        self.show_v = tk.BooleanVar(value=False)
        self._build()

    def _build(self):
        pad = {"padx": 8, "pady": 4}
        top = ttk.Frame(self)
        top.pack(fill="x", **pad)
        top.columnconfigure(1, weight=1)
        ttk.Label(top, text="Username").grid(row=0, column=0, sticky="w")
        ttk.Entry(top, textvariable=self.user_v).grid(row=0, column=1, sticky="ew", padx=6)
        ttk.Label(top, text="Cookie").grid(row=1, column=0, sticky="w")
        self.cookie_e = ttk.Entry(top, textvariable=self.cookie_v, show="*")
        self.cookie_e.grid(row=1, column=1, sticky="ew", padx=6)
        ttk.Checkbutton(top, text="Show", variable=self.show_v,
                        command=self._toggle_show).grid(row=1, column=2)
        ttk.Label(top, text="cf_clearance").grid(row=2, column=0, sticky="w")
        self.cf_e = ttk.Entry(top, textvariable=self.cf_v, show="*")
        self.cf_e.grid(row=2, column=1, sticky="ew", padx=6)
        ttk.Checkbutton(top, text="Show", variable=self.show_v,
                        command=self._toggle_show).grid(row=2, column=2)
        ttk.Label(top, text="User-Agent").grid(row=3, column=0, sticky="w")
        ttk.Entry(top, textvariable=self.ua_v).grid(row=3, column=1, sticky="ew", padx=6)
        ttk.Label(top, text="cf_clearance is tied to the browser's User-Agent: paste your "
                            "browser's exact UA (DevTools > Network > any request > User-Agent) "
                            "or Cloudflare will reject it.",
                  foreground="#555", wraplength=760, justify="left"
                  ).grid(row=4, column=1, sticky="w")

        bar = ttk.Frame(self)
        bar.pack(fill="x", **pad)
        self.btns = []
        for text, cmd in (("1. Verify login", self.do_verify),
                          ("2. Fetch my works", self.do_works),
                          ("3. Fetch my work skins", self.do_skins),
                          ("Run all", self.do_all),
                          ("Diagnose connection", self.do_diag)):
            b = ttk.Button(bar, text=text, command=cmd)
            b.pack(side="left", padx=3)
            self.btns.append(b)
        ttk.Checkbutton(bar, text="Include drafts", variable=self.drafts_v).pack(side="left", padx=10)
        ttk.Button(bar, text="Export JSON", command=self.export).pack(side="right", padx=3)

        pan = ttk.PanedWindow(self, orient="vertical")
        pan.pack(fill="both", expand=True, **pad)

        self.nb = ttk.Notebook(pan)
        self.works_tree = self._tree(("id", "title", "words", "chapters", "kind"),
                                     ("ID", "Title", "Words", "Chapters", "Type"),
                                     (80, 420, 80, 90, 80))
        self.skins_tree = self._tree(("id", "title", "kind"), ("ID", "Title", "Kind"),
                                     (80, 520, 100))
        self.skins_tree.bind("<Double-1>", self.show_skin_css)
        self.css_box = scrolledtext.ScrolledText(self.nb, font=("monospace", 10), wrap="none")
        self.nb.add(self.works_tree.master, text="Works")
        self.nb.add(self.skins_tree.master, text="Work skins (double-click for CSS)")
        self.nb.add(self.css_box, text="Skin CSS")
        pan.add(self.nb, weight=3)

        self.log_box = scrolledtext.ScrolledText(pan, height=10, font=("monospace", 9),
                                                 state="disabled")
        pan.add(self.log_box, weight=2)
        self.status = ttk.Label(self, text="Ready", anchor="w")
        self.status.pack(fill="x", padx=8, pady=(0, 6))

    def _toggle_show(self):
        ch = "" if self.show_v.get() else "*"
        self.cookie_e.config(show=ch)
        self.cf_e.config(show=ch)

    def _tree(self, cols, heads, widths):
        f = ttk.Frame(self.nb)
        t = ttk.Treeview(f, columns=cols, show="headings")
        for c, h, w in zip(cols, heads, widths):
            t.heading(c, text=h)
            t.column(c, width=w, anchor="w")
        sb = ttk.Scrollbar(f, orient="vertical", command=t.yview)
        t.configure(yscrollcommand=sb.set)
        t.pack(side="left", fill="both", expand=True)
        sb.pack(side="right", fill="y")
        return t

    # ---- plumbing -----------------------------------------------------
    def log(self, msg):
        def w():
            self.log_box.config(state="normal")
            self.log_box.insert("end", msg + "\n")
            self.log_box.see("end")
            self.log_box.config(state="disabled")
        self.after(0, w)

    def set_status(self, s):
        self.after(0, lambda: self.status.config(text=s))

    def fetcher(self):
        global UA
        UA = self.ua_v.get().strip() or UA
        if not self.cookie_v.get().strip():
            raise Ao3Error("Paste a cookie first.")
        f = Fetcher(self.cookie_v.get(), self.user_v.get(), self.log, self.cf_v.get())
        names = [c.split("=", 1)[0].strip() for c in f.cookie.split(";") if "=" in c]
        self.log(f"Sending cookies: {', '.join(names)} | UA: {UA[:50]}...")
        return f

    def run_bg(self, fn):
        def target():
            self.after(0, lambda: [b.config(state="disabled") for b in self.btns])
            try:
                fn()
            except Ao3Error as e:
                self.log(f"FAILED: {e}")
                self.set_status(f"Failed: {e}")
            except Exception as e:  # surface unexpected bugs instead of dying silently
                self.log(f"UNEXPECTED {type(e).__name__}: {e}")
                self.set_status(f"Error: {e}")
            finally:
                self.after(0, lambda: [b.config(state="normal") for b in self.btns])
        threading.Thread(target=target, daemon=True).start()

    # ---- actions ------------------------------------------------------
    def _verify(self, f):
        self.set_status("Verifying login...")
        detected = f.detect_user()
        self.log(f"Cookie OK. Logged in as: {detected}")
        if not f.username:
            f.username = detected
            self.after(0, lambda: self.user_v.set(detected))
        elif f.username.lower() != detected.lower():
            self.log(f"WARNING: typed username '{f.username}' differs from cookie owner "
                     f"'{detected}'. Using '{detected}'.")
            f.username = detected
            self.after(0, lambda: self.user_v.set(detected))
        self.set_status(f"Logged in as {detected}")

    def _works(self, f):
        self.set_status("Fetching works...")
        works = f.works(self.drafts_v.get())
        self.results["works"] = works

        def fill():
            self.works_tree.delete(*self.works_tree.get_children())
            for w in works:
                self.works_tree.insert("", "end", values=(
                    w["id"], w["title"], w["words"], w["chapters"],
                    "draft" if w.get("draft") else "posted"))
        self.after(0, fill)
        self.log(f"Found {len(works)} work(s).")
        if not works:
            self.log("0 works parsed although login succeeded: AO3 markup may have changed, "
                     "or this account has no works under this username/pseud.")
        self.set_status(f"{len(works)} works")

    def _skins(self, f):
        self.set_status("Fetching skins...")
        skins = f.skins()
        self.results["skins"] = skins

        def fill():
            self.skins_tree.delete(*self.skins_tree.get_children())
            for s in skins:
                self.skins_tree.insert("", "end", values=(s["id"], s["title"], s["kind"]))
        self.after(0, fill)
        self.log(f"Found {len(skins)} skin(s).")
        self.set_status(f"{len(skins)} skins")

    def do_diag(self):
        def go():
            f = self.fetcher()
            self.set_status("Diagnosing...")
            parts = [c.strip() for c in f.cookie.split(";") if c.strip()]
            no_cf = "; ".join(c for c in parts if not c.startswith(("cf_clearance=", "__cf")))
            f.probe("no cookies", "")
            if no_cf:
                f.probe("login cookies only (no Cloudflare ones)", no_cf)
            f.probe("all cookies as pasted", f.cookie)
            self.log("Compare: if 'no cookies' is fast but a cookie variant times out, "
                     "that cookie set is the cause.")
            self.set_status("Diagnosis done, see log")
        self.run_bg(go)

    def do_verify(self):
        self.run_bg(lambda: self._verify(self.fetcher()))

    def do_works(self):
        def go():
            f = self.fetcher()
            self._verify(f)
            self._works(f)
        self.run_bg(go)

    def do_skins(self):
        def go():
            f = self.fetcher()
            self._verify(f)
            self._skins(f)
        self.run_bg(go)

    def do_all(self):
        def go():
            f = self.fetcher()
            self._verify(f)
            self._works(f)
            self._skins(f)
        self.run_bg(go)

    def show_skin_css(self, _evt):
        sel = self.skins_tree.selection()
        if not sel:
            return
        sid = int(self.skins_tree.item(sel[0], "values")[0])

        def go():
            f = self.fetcher()
            f.username = self.user_v.get().strip()
            self.set_status(f"Fetching CSS for skin {sid}...")
            css = f.skin_css(sid) or f.edit_skin_css(sid)
            for s in self.results["skins"]:
                if s["id"] == sid:
                    s["css"] = css

            def show():
                self.css_box.delete("1.0", "end")
                self.css_box.insert("1.0", css or "(no CSS found)")
                self.nb.select(self.css_box)
            self.after(0, show)
            self.log(f"Skin {sid}: {len(css)} chars of CSS")
            self.set_status(f"Skin {sid} loaded")
        self.run_bg(go)

    def export(self):
        path = filedialog.asksaveasfilename(defaultextension=".json",
                                            initialfile="ao3_fetch_result.json")
        if path:
            with open(path, "w", encoding="utf-8") as fh:
                self.results["log"] = self.log_box.get("1.0", "end").splitlines()
            json.dump(self.results, fh, indent=2, ensure_ascii=False)
            messagebox.showinfo("Exported", f"Saved to {path}")


if __name__ == "__main__":
    App().mainloop()
