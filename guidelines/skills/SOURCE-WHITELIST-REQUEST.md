# Requesting a Fandom or Lore Source Allowlist Entry

Ensemble restricts external URLs inside community `SKILL.md` files to a curated HTTPS allowlist (`ALLOWED_REFERENCE_DOMAINS` in `crates/ensemble-mcp/src/skill_security.rs` and `ensemble-skillchecks-ci/src/ensemble_skill_ci/scanner.py`). This protects writers from malicious links while still letting AI agents check up-to-date wiki entries, lore forums, and canon recaps.

If a legitimate fanwork wiki, encyclopedia, or forum is missing from the allowlist, submit a structured request using the GitHub Issue Form:

- **Ensemble Desktop repo:** `https://github.com/Ensemble-by-MizProject/ensemble/issues/new?template=whitelist-fandom-source.yml`
- **Skill CI repo:** `https://github.com/Ensemble-by-MizProject/ensemble-skillchecks-ci/issues/new?template=whitelist-fandom-source.yml`

---

## Eligibility Requirements

1. **Strict HTTPS & Clean Hostname:** ASCII-only domain, HTTPS-only, no Punycode (`xn--`), no raw IP addresses, no URL shorteners, and no raw file-hosting or paste sites.
2. **Live Screenshots:** Attach screenshots of the homepage, a sample lore/character/thread page, and the browser address bar showing `https://` and the exact domain.
3. **5-Year Consistent Wayback Machine History:** Provide `web.archive.org` capture links and screenshots from 5+ years ago, ~2 to 3 years ago, and a recent capture. The site must have served the **same fandom, wiki, or lore purpose continuously** across those 5+ years. Repurposed or expired domains that hosted unrelated content previously are rejected.
4. **Migration Exception (Official Notice Required):** If an established wiki moved to a new dedicated domain less than 5 years ago (for example, Minecraft Wiki moving away from Fandom to `minecraft.wiki`), provide:
   - 5+ years of consistent Wayback Machine history for the **predecessor** wiki or site.
   - A link and screenshot of the **official migration notice** (community vote/RFC, pinned legacy banner, or official publisher/admin announcement).
   - Evidence that the established community or admins run the new domain rather than a scraper or clone.
5. **Safety Verification:** Provide clean status screenshots or summaries from **VirusTotal** and/or **Google Safe Browsing Site Status**, confirming HTTPS-only delivery, no forced downloads, and no malicious redirects.

---

## Copy-Paste Draft (Optional Offline Prep)

Use this draft if preparing evidence before opening the GitHub Issue Form:

```markdown
### Proposed Domain
`example-lore.wiki`

### Source Category
- [ ] Fandom Wiki / Lore Encyclopedia
- [ ] Community Lore Forum / Discussion Board
- [ ] Official Franchise Database / Glossary
- [ ] Independent Migrated Wiki
- [ ] Other Lore Source

### Fandom(s) & Canon Justification
- Fandom / franchise:
- Types of canon facts documented:
- Why existing allowlisted hosts do not already cover this:

### Live Site Screenshots
1. Homepage screenshot: (drag and drop image here)
2. Sample character / lore / discussion page screenshot: (drag and drop image here)
3. Address bar screenshot showing `https://` and exact domain: (drag and drop image here)

### Wayback Machine 5-Year History & Consistency Proof
- Capture 5+ years ago: (date, `web.archive.org` URL, and screenshot)
- Capture ~2 to 3 years ago: (date, `web.archive.org` URL, and screenshot)
- Recent capture: (date, `web.archive.org` URL, and screenshot)
- Consistency confirmation (same fandom/lore service throughout, not repurposed):

### Official Migration Notice (Required only if domain is under 5 years old)
- Predecessor domain & 5-year Wayback Machine captures + screenshots:
- Official migration notice URL & screenshot:
- Proof of community/admin continuity:

### Safety Verification
- VirusTotal result (summary + screenshot):
- Google Safe Browsing Site Status result (summary + screenshot):
- HTTPS-only / redirect / forced-download observations:

### Checklist
- [ ] Strict `https://`, ASCII-only hostname, no Punycode, IP literal, URL shortener, or raw paste/file host.
- [ ] Live site screenshots (including HTTPS address bar) attached.
- [ ] 5+ years of consistent Wayback Machine history attached, OR official migration notice + 5+ years of predecessor history.
- [ ] Clean status confirmed on VirusTotal and/or Google Safe Browsing Site Status.
```
