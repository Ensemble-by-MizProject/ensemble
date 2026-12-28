---
name: ensemble-localization
version: 1.0.0
category: utility
subcategory: localization-and-scripts
description: Translation and cross-cultural localization for AO3 fanfiction in Ensemble. Use when an author translates their own work into another language, writes characters or settings from another country/region, or needs accurate handling of local objects, customs, dialects, honorifics, idioms, and regional varieties without stereotypes or stiff literal phrasing.
---

# Translation & Cross-Cultural Localization Guide

Good localization makes a story read naturally in its target language and makes foreign settings feel lived-in rather than googled on the spot. Always preserve the author's voice and intent over textbook literalism.

## 1. Establish the Localization Contract Up Front

Before translating or rewriting regional details, align with the author on three choices and save them to `localization.md` via `write_agentic_file`:

- **Mode:** Translating the author's own work into another language, or grounding characters/settings from another country in the current prose language.
- **Regional Variety:** Target spelling, vocabulary, units, currency, and date/time conventions (e.g., US vs. UK/AU English, Latin American vs. Castilian Spanish, metric vs. imperial).
- **Foreignization vs. Domestication:** Decide whether honorifics, kinship terms, and local nouns stay untranslated (e.g., `-san`, `oppa`, `kuya`, `konbini` with optional end-note glosses) or get adapted into target-language equivalents. Apply the chosen rule consistently.

## 2. Translating an Author's Own Work

- **Translate Voice, Not Just Words:** Adapt idioms, humor, pacing, swearing intensity, and character speech tics so they carry the same emotional weight in the target language instead of producing stiff word-for-word phrasing.
- **Respect Fandom Terminology:** Check whether the fandom uses official localized names, fan-standard terms, or original-language loanwords for attacks, titles, places, and ships. Ask the author if conventions conflict.
- **Protect Original Prose:** Never overwrite original-language chapters silently. Confirm whether the author wants to work in a separate `.ao3proj` copy, add parallel chapters, or replace chapter HTML in place before calling `update_chapter_html`.
- **Keep AO3 Formatting & Metadata Clean:** Preserve existing `<p>`, `<em>`, `<strong>`, `<blockquote>`, and `#workskin` classes across translations, run `get_problems` after edits, and offer to update the work's language field via `update_project_metadata` when publishing a translated edition.

## 3. Grounding Foreign Settings, Objects & Local Culture

- **Verify Real-World Details (No Stereotypes):** Check everyday specifics—transit, food, architecture, school systems, seasons/hemispheres, naming order, and social etiquette—rather than falling back on tourist clichés or media tropes. Tell the user before searching externally; for hyper-local or niche regional details, collaborate directly with the author instead of guessing.
- **Filter Through POV Familiarity:** Describe local things the way the POV character would experience them. A local character treats everyday items (a jeepney, a konbini, a kettle, street-food stalls) as normal without pausing to explain them; an outsider notices sensory details, friction, or unfamiliarity.
- **Avoid Immersion-Breaking Glosses:** Do not insert dry encyclopedia definitions or clunky mid-sentence parentheticals like `konbini (Japanese convenience store)` into narrative prose. Let context carry the meaning, or place brief cultural notes in the chapter's AO3 end notes if the author wants a glossary.
- **No Exoticizing or Preaching:** Treat local customs, slang, and daily life as grounded and ordinary—neither romanticized nor turned into a lecture for the reader.

## 4. Dialogue, Code-Switching & Dialect Craft

- Convey regional or multilingual voice through word choice, sentence rhythm, and register shifts (formal vs. casual address, speaking to elders vs. peers) rather than heavy phonetic "eye-dialect" spelling that reads like caricature.
- Keep code-switching natural to how bilingual speakers actually switch (fillers, kinship terms, emotional exclamations, culturally untranslatable nouns) instead of sprinkling random textbook words into otherwise flat dialogue.

## 5. Persist Glossaries & Cultural Notes in Ensemble

- Record recurring name renderings, fandom terms, honorific policies, dialect choices, and verified cultural facts in `localization.md` or `glossary.md` (`write_agentic_file`) and relevant location/culture entries in `manage_lore_data`.
- Read `localization.md` (`read_agentic_file`) before translating or drafting subsequent chapters so terminology and regional voice stay consistent across sessions and models.