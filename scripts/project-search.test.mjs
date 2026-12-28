import assert from "node:assert/strict";
import test from "node:test";
import { PAGE_SIZE, replaceDocument, richLines, searchDocument } from "../src/lib/projectSearch.ts";

function search(body, query, scope = "all", options = {}, offset = 0) {
  return searchDocument({ body, options: { query, scope, matchCase: false, wholeWord: false, ...options }, offset });
}

test("formatted prose includes inline text and excludes attributes and comments", () => {
  const html = '<p title="quiet">A <em>quiet</em> room &amp; door</p><!--quiet-->';
  const [rich, raw] = search(html, "quiet");
  assert.equal(rich.count, 1);
  assert.equal(raw.count, 3);
  const [phrase, markup] = search(html, "quiet room & door");
  assert.equal(phrase.hits[0].column, 3);
  assert.equal(markup.count, 0);
});

test("rich text separates breaks and images, skips executable and style content", () => {
  assert.deepEqual(richLines('<script>hidden</script><style>hide</style><p>A<br>B<img alt="alt">C</p><p> D   E </p>'), ["A", "B", "C", "D E"]);
});

test("whole words honor accents, combining marks, case and underscores", () => {
  const body = "Dagat dagat Dagatan édagat dagat_ dagat\u0301";
  assert.equal(search(body, "dagat", "html", { wholeWord: true })[0].count, 2);
  assert.equal(search(body, "dagat", "html", { wholeWord: true, matchCase: true })[0].count, 1);
});

test("transferable bytes preserve literal CSS punctuation and CodeMirror columns", () => {
  const data = new TextEncoder().encode("/* hello */\r\n  .a+b { display: block; }");
  const [css] = search(data.buffer, ".a+b", "css");
  assert.equal(css.mode, "css");
  assert.equal(css.hits[0].line, 2);
  assert.equal(css.hits[0].column, 3);
  assert.equal(css.hits[0].match, ".a+b");
});

test("counts every match and bounds the result payload for each page", () => {
  const html = "red ".repeat(10001);
  const [first] = search(html, "red", "html");
  assert.equal(first.count, 10001);
  assert.equal(first.hits.length, PAGE_SIZE);
  const [last] = search(html, "red", "html", {}, 10000);
  assert.equal(last.hits.length, 1);
  assert.equal(last.hits[0].column, 40001);
  assert.deepEqual(search(html, "   "), []);
});

function replace(body, query, replacement, scope = "all", target, options = {}) {
  return replaceDocument({ body, replacement, target, chapterId: scope === "css" ? null : "one",
    options: { query, scope, matchCase: false, wholeWord: false, ...options } });
}

test("All counts the same prose once, keeps distinct markup, and never reprocesses an insertion", () => {
  const result = replace('<p title="rain">Rain and rain</p>', "rain", "rainfall");
  assert.equal(result.count, 3);
  assert.equal(result.edit.after, '<p title="rainfall">rainfall and rainfall</p>');
});

test("Rich Text escapes new prose without replacing tags, attributes or comments", () => {
  const html = '<p title="A &amp; B">A &amp; <strong>B and C</strong><!--B--></p>';
  assert.equal(replace(html, "A & B", "<x>&", "rich").edit.after,
    '<p title="A &amp; B">&lt;x&gt;&amp;<strong> and C</strong><!--B--></p>');
  assert.equal(replace("<p>1   2 &amp; 3</p>", "1 2 &", "4", "rich").edit.after, "<p>4 3</p>");
  assert.equal(replace("<p>one & two</p>", "&", "and", "rich").edit.after, "<p>one and two</p>");
});

test("a single selected occurrence can be removed and a stale occurrence is rejected", () => {
  const html = "<p>fox <em>fox</em> fox</p>";
  const target = search(html, "fox", "rich")[0].hits[1];
  assert.equal(replace(html, "fox", "", "rich", target).edit.after, "<p>fox <em></em> fox</p>");
  assert.throws(() => replace("<p>fox</p>", "fox", "foxes", "rich", target), /Stale/);
});

test("replacement respects case and whole words across every page and preserves CRLF", () => {
  const css = ".red .redder .Red\r\n".repeat(50);
  const result = replace(css, "red", "$1", "css", undefined, { wholeWord: true, matchCase: true });
  assert.equal(result.count, 50);
  assert.equal(result.edit.after, ".$1 .redder .Red\r\n".repeat(50));
});
