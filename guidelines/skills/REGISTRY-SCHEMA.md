# Ensemble Skills Registry & Revocation Schema (`schemaVersion: 1`)

Shared data contract consumed by:
- **Ensemble Desktop (`ensemble`)** (`SkillsScreen`, `MarketplaceScreen`, and MCP runtime skill firewall)
- **`MizProject/mizproject_web`** (public web dashboard, individual skill breakdown pages, pack views, advisories, and uploader submission flow)
- **`Ensemble-by-MizProject/ensemble-marketplace-repository`** (public curated registry repo and GitHub Actions scanner)
- **`Ensemble-by-MizProject/ensemble-vulnerability-reports`** (public maintainer-audited revocation blacklist)

All timestamps use RFC 3339 UTC strings (`YYYY-MM-DDTHH:MM:SSZ`). All checksums are lowercase 64-character SHA-256 hex strings. All Git commit SHAs are lowercase 40-character hex strings. All skill versions use strict SemVer (`MAJOR.MINOR.PATCH`).

---

## 1. Canonical Coordinates & Free-Tier Hosting Topology

| Component | Canonical Location | Notes |
|---|---|---|
| Marketplace Registry Repo | `https://github.com/Ensemble-by-MizProject/ensemble-marketplace-repository` | Public repo (unlimited free GitHub Actions minutes). Hosts `repos.json` and CI-built `catalog.json`. |
| Vulnerability & Revocation Repo | `https://github.com/Ensemble-by-MizProject/ensemble-vulnerability-reports` | Public repo. Hosts maintainer-audited `revocations.json` global kill switch. |
| Private Backup Repo | Private mirror under `Mizumo-prjkt` | Updated via lightweight Actions mirror push after public scans finish (keeps private Actions minutes near zero). |
| Primary Web Dashboard | **Cloudflare Pages** (`mizproject-web`) | Unlimited static bandwidth; hosts static app shell + lightweight uploader-only GitHub OAuth Pages Functions. |
| Secondary Web Mirror | **Vercel** (`mizproject-web`) | Secondary static mirror; zero serverless scraping or file proxying. |

### Zero-Rebuild Client-Side Fetch Order & `304 Not Modified`

Neither Cloudflare Pages nor Vercel rebuilds when `catalog.json` or `revocations.json` changes. Both `mizproject-web` and Ensemble Desktop fetch the JSON files directly using conditional `If-None-Match` (`ETag`) requests so unchanged polls return `304 Not Modified` with minimal bandwidth:

1. **Catalog (`catalog.json`):**
   - Primary: `https://raw.githubusercontent.com/Ensemble-by-MizProject/ensemble-marketplace-repository/main/catalog.json`
   - CDN Fallback: `https://cdn.jsdelivr.net/gh/Ensemble-by-MizProject/ensemble-marketplace-repository@main/catalog.json`
2. **Revocations (`revocations.json`):**
   - Primary: `https://raw.githubusercontent.com/Ensemble-by-MizProject/ensemble-vulnerability-reports/main/revocations.json`
   - CDN Fallback: `https://cdn.jsdelivr.net/gh/Ensemble-by-MizProject/ensemble-vulnerability-reports@main/revocations.json`
3. **Individual `SKILL.md` Downloads (Direct from GitHub, Never Proxied):**
   - `https://raw.githubusercontent.com/{owner}/{repo}/{commit_sha}/{slug}/SKILL.md`
4. **Full Repo Pack Inspections (Direct from GitHub, Sealed In Memory):**
   - Sealed tag probe: `https://github.com/{owner}/{repo}.git/info/refs?service=git-upload-pack` (`refs/tags/vMAJOR.MINOR.PATCH-YYYYMMDD.<12hex>`)
   - Sealed CI manifest: `https://github.com/{owner}/{repo}/releases/download/{releaseTag}/bundle-manifest.json`
   - Pinned archive: `https://codeload.github.com/{owner}/{repo}/zip/{commit_sha}`

---

## 2. `repos.json` (Curated Input in `ensemble-marketplace-repository`)

Maintainer-approved list of public GitHub repositories allowed to be indexed. Entries are added only after uploader identity verification and manual supply-chain trust review (never auto-merged).

```json
{
  "schemaVersion": 1,
  "updatedAt": "2026-12-19T00:00:00Z",
  "repositories": [
    {
      "repo": "alice-writes/slow-burn-skills",
      "ownerId": 12345678,
      "ownerLogin": "alice-writes",
      "trustedBy": "Mizumo-prjkt",
      "approvedAt": "2026-12-19T00:00:00Z",
      "notes": "Verified original fandom-agnostic pacing guides."
    }
  ]
}
```

- **`ownerId`:** Permanent numeric GitHub user/organization ID. Prevents namespace hijacking if a GitHub username is renamed or re-registered (repojacking).
- **Reserved `ownerLogin` values (rejected):** `community`, `local`, `ensemble`, `bundled`, `system`, `official`.

---

## 3. `catalog.json` (CI-Generated Output in `ensemble-marketplace-repository`)

Single static index storing both **`packs[]`** (collection summaries) and flat **`skills[]`** (first-class single-skill breakdown records for search, filtering, and single-skill installs).

```json
{
  "schemaVersion": 1,
  "generatedAt": "2026-12-19T04:00:00Z",
  "packs": [
    {
      "repo": "alice-writes/slow-burn-skills",
      "owner": "alice-writes",
      "ownerId": 12345678,
      "branch": "main",
      "commitSha": "0123456789abcdef0123456789abcdef01234567",
      "skillCount": 2,
      "skillIds": [
        "alice-writes/slow-burn-pacing",
        "alice-writes/subtext-checker"
      ],
      "fetchedAt": "2026-12-19T04:00:00Z"
    }
  ],
  "skills": [
    {
      "id": "alice-writes/slow-burn-pacing",
      "slug": "slow-burn-pacing",
      "author": "alice-writes",
      "ownerId": 12345678,
      "repo": "alice-writes/slow-burn-skills",
      "branch": "main",
      "commitSha": "0123456789abcdef0123456789abcdef01234567",
      "title": "Slow Burn Pacing",
      "description": "Track emotional beats, unspoken tension, and scene transitions across multi-chapter slow-burn drafts in Ensemble.",
      "version": "1.0.0",
      "tags": ["romance", "slow-burn", "pacing"],
      "fandom": "Original Fiction",
      "byteSize": 2418,
      "sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
      "rawUrl": "https://raw.githubusercontent.com/alice-writes/slow-burn-skills/0123456789abcdef0123456789abcdef01234567/slow-burn-pacing/SKILL.md",
      "installSpec": "alice-writes/slow-burn-skills@0123456789abcdef0123456789abcdef01234567#slow-burn-pacing",
      "deepLink": "ensemble://install-skill?repo=alice-writes/slow-burn-skills&skill=slow-burn-pacing&sha=0123456789abcdef0123456789abcdef01234567&version=1.0.0"
    }
  ]
}
```

### Field Guarantees
- Every entry in `skills[]` is backed by an immutable `ensemble-ci-checks` sealed release tag (`releaseTag`, `contentSha256`, `ciVerdict`), strict SemVer `version` parsing, `validate_skill_markdown`, `prompt_guard::detect_suspicious_directives`, and cross-filtering against `revocations.json`. Legacy `branch` remains optional for backward compatibility.
- `installSpec` works immediately via copy/paste inside Ensemble desktop even if OS protocol handlers (`ensemble://`) are unavailable (for example, portable Linux AppImages).
- `deepLink` must never auto-install; Ensemble always fetches directly from GitHub, verifies `sha256`, re-runs both static audit passes locally, and opens `SkillSecurityReviewModal` for explicit user approval.

---

## 4. `revocations.json` (Global Blacklist in `ensemble-vulnerability-reports`)

Maintainer-approved kill switch disabling compromised skills globally across `mizproject-web`, `catalog.json`, and Ensemble desktop (including offline enforcement via local cache).

```json
{
  "schemaVersion": 1,
  "updatedAt": "2026-12-19T04:00:00Z",
  "advisories": [
    {
      "advisoryId": "ENSEMBLE-ADV-2026-001",
      "severity": "critical",
      "scope": "sha256",
      "reason": "Embedded prompt-injection directive attempting to bypass Ask before write approval.",
      "reportedAt": "2026-12-19T02:00:00Z",
      "affected": {
        "sha256": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
        "repo": "example-user/bad-skills",
        "ownerId": 99999999,
        "commitSha": "fedcba9876543210fedcba9876543210fedcba98",
        "slug": "bad-helper"
      }
    }
  ]
}
```

### Supported Blocking Scopes (`scope`)
1. **`"sha256"`:** Permanently blocks the exact compromised `SKILL.md` hash anywhere, even if copied or renamed into another repository.
2. **`"commit"`:** Blocks every skill extracted from the specified `repo` + `commitSha`.
3. **`"repo"`:** Permanently disables every skill from `repo` regardless of future commits or hashes.
4. **`"owner_id"`:** Permanently disables every skill from the numeric GitHub `ownerId` (survives username renames).

### Severity Values
- `"critical"` | `"high"` | `"medium"` | `"low"`

### Governance Rule & Private Reporting
Never allow automated merges into `revocations.json`. All advisories require maintainer verification and approval on `main` to prevent malicious takedown abuse against legitimate authors. Reporters submit findings privately via GitHub Private Vulnerability Reporting (`https://github.com/Ensemble-by-MizProject/ensemble-vulnerability-reports/security/advisories/new`) using `VULNERABILITY-REPORT-DRAFT.md` (supports drag-and-drop screenshots and structured references).

---

## 5. Desktop Local State Files (`~/.config/Ensemble/skills/`)

Both files are written atomically with `0600` permissions (Unix) or owner-only DACLs (Windows).

### `community_sources.json` (Per-Skill Provenance)

```json
{
  "schemaVersion": 1,
  "skills": {
    "alice-writes/slow-burn-pacing": {
      "repo": "alice-writes/slow-burn-skills",
      "ownerId": 12345678,
      "branch": "main",
      "commitSha": "0123456789abcdef0123456789abcdef01234567",
      "version": "1.0.0",
      "sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
      "installedAt": "2026-12-19T04:10:00Z",
      "installMode": "single"
    }
  }
}
```

- `installMode`: `"single"` | `"pack-selected"` | `"local-md"`.
- Enables targeted manual **Check Updates** (only fetches actually installed skills after `info/refs` detects a new `commitSha`) and collision detection across local imports and sibling repositories under the same GitHub owner.

### `revocations_cache.json` (Offline Kill-Switch Cache)

```json
{
  "schemaVersion": 1,
  "etag": "\"abc123def456\"",
  "fetchedAt": "2026-12-19T04:15:00Z",
  "revocations": {
    "schemaVersion": 1,
    "updatedAt": "2026-12-19T04:00:00Z",
    "advisories": []
  }
}
```

---

## 6. CI Pipeline Spec (`ensemble-marketplace-repository`)

1. **Triggers:** `pull_request`, `push` on `repos.json` or workflow files, `schedule` (every 6 to 12 hours), and `workflow_dispatch`.
2. **Least Privilege & Action Pinning:** `permissions: contents: write` only on the build job that commits `catalog.json`; pin every GitHub Action to a 40-char commit SHA.
3. **Validation Steps:**
   - Fetch `revocations.json` from `Ensemble-by-MizProject/ensemble-vulnerability-reports`.
   - For each approved entry in `repos.json`:
     - Verify numeric `ownerId` still matches the repository owner.
     - Probe `info/refs?service=git-upload-pack` for the latest sealed `ensemble-ci-checks` release tag (`refs/tags/vMAJOR.MINOR.PATCH-YYYYMMDD.<12hex>`), ignoring mutable branches.
     - Download and verify `bundle-manifest.json` from that GitHub Release (`verdict` in `PASS`/`WARN`, matching `commitSha` and `contentSha256`).
     - Download pinned `codeload` ZIP in bounded memory and verify every skill's SHA-256 against the manifest.
     - Validate strict SemVer `version`, `validate_skill_slug`, and run Ensemble's `skill-scanner` binary (`validate_skill_markdown` + `prompt_guard`).
     - Exclude any skill/commit/repo/owner matched by `revocations.json`.
   - Emit `catalog.json` and commit **only if bytes changed** (avoids churn and unnecessary history).
4. **Private Backup Mirror:** Run a lightweight fast-forward push job copying verified commits to the private backup repository under `Mizumo-prjkt` using a repo-scoped deploy key or fine-grained token.
