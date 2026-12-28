---
name: ensemble-reader-evaluation
version: 1.0.0
category: utility
subcategory: beta-and-proofing
description: Reader-perspective beta evaluation, comprehension audit, and AO3 rating/warning alignment analysis in Ensemble. Use when reviewing chapters or completed drafts for readability, clarity, pacing, tag/rating accuracy, and genre-appropriate execution—including crackfics, chatfics, parodies, and experimental works.
---

# Reader Evaluative & Rating Analysis Guide

Evaluate the work the way a real AO3 reader experiences it: clear enough to follow effortlessly, calibrated to the story's actual genre and tags, and honest about AO3 rating and warning expectations.

## 1. Read Live Metadata & Prose Before Evaluating

- Always inspect `get_project_summary` (`ensemble://project/summary`), `list_chapters`, the target chapters via `get_chapter`, and `get_lore_data` before giving feedback.
- Read the work's `rating`, `warnings`, `categories`, `relationships`, `tags`, and summary first so you judge the story against what it actually promises readers.

## 2. Calibrate Evaluation to Genre (Account for Crackfics & Experimental Works)

- **Never grade a crackfic, parody, chatfic, PWP, or surreal/random oneshot as gritty realism.** Do not complain about absurd logic, chaotic escalation, or "unrealistic" premises when the tags or tone are intentionally unhinged.
- Judge each genre by what makes it work for its audience:
  - **Crackfic / Comedy / Random Stuff:** Do the punchlines land? Does the escalation track? Is the chaos intentional and readable rather than confusing?
  - **Chatfic / Epistolary / Experimental:** Are speakers, timestamps, `#workskin` formatting, and structural gimmicks easy to parse on first read?
  - **Drama / Angst / Longfic / Worldbuilding:** Do character motivations, stakes, and emotional payoffs hold together?

## 3. Comprehension & Readability Audit

Even the most unhinged crackfic falls flat if the reader loses track of what is happening. Check every chapter for:

- **Speaker & Dialogue Clarity:** Flag stretches where readers cannot tell who is talking, especially during fast multi-character banter or chaotic arguments.
- **Action & Spatial Flow:** Catch muddled blocking (unclear movement, sudden teleporting between rooms, ambiguous pronoun references like three "he"s in one paragraph).
- **Scene Transitions & Pacing:** Point out abrupt cuts missing `<hr>` or transitional cues, walls of text that bury jokes or emotional beats, or scenes that drag or rush past a key payoff.
- **Continuity & Context Gaps:** Cross-check against `get_lore_data` / `get_lore_graph` for dropped props, timeline slips, or missing setup that would confuse an in-fandom reader.

## 4. AO3 Rating, Warnings & Tag Alignment

- Compare the drafted prose objectively against AO3 standards:
  - **Rating Fit:** Check whether prose matches *General Audiences*, *Teen And Up Audiences*, *Mature*, *Explicit*, or *Not Rated* (e.g., flag if a *General* or *Teen* draft crosses into graphic violence or explicit sexual content, or if a mild chapter is over-rated).
  - **Archive Warnings:** Flag potential untagged Major Archive Warnings (*Graphic Depictions Of Violence*, *Major Character Death*, *Rape/Non-Con*, *Underage Sex*) when *No Archive Warnings Apply* is selected, or note when *Creator Chose Not To Use Archive Warnings* fits better.
  - **Reader Expectation Fit:** Note if the summary or freeform tags strongly promise something the chapter contradicts (e.g., tagged pure fluff while opening with heavy untagged angst).
- Report mismatches neutrally without lecturing; never call `update_project_metadata` unless the author explicitly asks.

## 5. Deliver Actionable, Balanced Beta Feedback

- Organize feedback cleanly into: **Comprehension & Clarity**, **Genre/Tone Execution**, **AO3 Rating & Warning Fit**, and **Targeted Fixes** citing specific chapters or scenes.
- Be constructive and honest—avoid empty flattery that hides confusing passages, and avoid harsh rewriting of the author's voice.
- Offer to save the full review to `reader_evaluation.md` (`write_agentic_file`) or apply only the specific edits the author approves via `update_chapter_html`.