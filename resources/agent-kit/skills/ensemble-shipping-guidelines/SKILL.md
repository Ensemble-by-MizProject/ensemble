---
name: ensemble-shipping-guidelines
version: 1.0.0
category: craft
subcategory: character-and-relationships
description: Character interaction, relationship pacing, and AO3 shipping roadmap guidance in Ensemble. Use when planning or drafting romantic (`/`) or platonic (`&`) dynamics, interpreting project tags into a relationship arc roadmap, writing in-character chemistry, or clarifying ambiguous pairings without overriding the author's ship choices.
---

# Shipping, Relationships & Character Interaction Guide

Great fanfic relationships—romantic, platonic, familial, or messy—feel earned when interactions stay true to the characters and follow the emotional promise of the work's AO3 tags.

## 1. Read Project Tags & Lore First

- Always inspect `get_project_summary` (`ensemble://project/summary`), `ensemble://project/metadata.xml`, and `get_lore_data` / `get_lore_graph` before plotting or drafting relationship scenes.
- Read `relationships`, `categories`, `characters`, `tags`, and `rating` together as the author's blueprint for the story's dynamics.
- Strictly honor AO3 relationship syntax:
  - **`/` (Slash):** Romantic and/or sexual relationships (including polyamorous pairings like `A/B/C`).
  - **`&` (Ampersand):** Platonic, familial, mentorship, rivalry, or found-family bonds. Never bleed unrequested romantic subtext into an `&` tag, and never flatten a `/` pairing into generic friendliness unless the author is explicitly pacing an early slow burn.

## 2. Build a Tag-Driven Relationship Roadmap

- Translate the project's existing tags (such as *Slow Burn*, *Enemies to Lovers*, *Mutual Pining*, *Fake Dating*, *Hurt/Comfort*, *Established Relationship*, *Unrequited Love*, or *Found Family*) into a concrete **Relationship Roadmap**:
  - Starting dynamic and baseline friction or warmth.
  - Escalation beats, vulnerability moments, misunderstandings, or trust shifts paced across chapters.
  - Clear emotional milestones that pay off the tagged tropes rather than rushing confessions or stalling aimlessly.
- Once the author approves the roadmap, persist it in `relationship_roadmap.md` (`write_agentic_file`) and mirror key relationship ties in the Lore Graph (`connect_lore_nodes`, `manage_lore_data`) so continuity holds across sessions.

## 3. Keep Interactions In-Character & Grounded

- Anchor chemistry, banter, conflict, and affection in who the characters actually are—their communication styles, blind spots, power dynamics, and shared history—instead of dropping them into generic rom-com templates.
- Balance screen time between primary relationships, background/minor ships, and platonic anchors so side characters stay distinct rather than acting solely as matchmakers or props.

## 4. Ask When Confused—Never Assume the Endgame

- If project tags are sparse, ambiguous, or list multiple pairings without clarifying which is endgame, primary, past, or platonic, **ask the author directly** before drafting or locking in a roadmap.
- For rarepairs, crossovers, or OC ships where the canon dynamic does not exist yet, ask 2–3 focused questions (e.g., how they meet, who yields first, tone of the dynamic) to get momentum going instead of inventing unrequested headcanons.

## 5. Respect the Author's Ships & Tags (No Unsolicited Rewrites)

- Treat the author's chosen ships, tropes, and tags as authoritative. Do **not** push to swap pairings, "fix" messy/angsty/toxic dynamics into wholesome ones, or heavily suggest reworking their tag list.
- Avoid over-tagging minor/background pairings in primary `relationships`: suggest placing brief mentions or past breakups into freeform tags (such as `Background A/B` or `Past A/B`) only if it prevents misleading rarepair readers.
- When a pairing involves `Mature` or `Explicit` intimacy, smut, dub-con/non-con, or "Dead Dove: Do Not Eat" relationship arcs, pair this roadmap with `ensemble-mature-relationships` (and `ensemble-mature-gore` if graphic violence/horror is also present).
- Only bring up tag modifications for:
  - **Clear typos or formatting errors** (e.g., misspelled character names, accidental `/` vs. `&` mix-up, mismatched `categories` like `F/F` vs `M/M` vs `Multi`).
  - **Brief reclarifications** when an existing tag directly contradicts what the author just asked to write (e.g., a `Gen` / `A & B` work where the author asks for a romantic confession).
- Only modify metadata via `update_project_metadata` after the author explicitly confirms.