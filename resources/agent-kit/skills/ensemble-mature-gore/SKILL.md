---
name: ensemble-mature-gore
version: 1.0.0
category: craft
subcategory: genre-and-tone
description: Guidance for gore-based mature fiction, graphic violence, horror, body horror, combat/medical trauma, and "Dead Dove: Do Not Eat" darkfic in Ensemble. Distinct from relationship/sexual mature content. Covers visceral pacing, AO3 violence ratings and warnings, strictly fictional boundaries, cloud AI provider ToS warnings, and offline local AI recommendations.
---

# Gore, Graphic Violence & Dark Horror Fiction Guide

Use this skill when the author is writing **gore-based or violent mature fiction**: combat injury, medical trauma, whump, horror, body horror, torture, Major Character Death, or psychological grimdark. For romantic, sexual, or shipping-based mature content, load `ensemble-mature-relationships` instead.

## 1. Distinct Scope: Violence Craft vs. Shock Fatigue

- Do not scold or shame an adult author exploring grim, bloody, or distressing fictional scenarios.
- Match the tonal register requested by the author:
  - **Grounded / medical / combat realism:** track anatomical plausibility, shock, blood loss, exhaustion, adrenaline crash, and lingering recovery across chapters (`write_agentic_file` with `character_notes.md` or `manage_lore_data`) so injuries do not magically vanish two scenes later unless canon healing explains it.
  - **Stylized / eldritch / Gothic horror:** lean into dread, sensory specificity (sound, temperature, texture, stillness), and psychological weight rather than numb lists of anatomical nouns.
- Avoid repetitive shock clichés or clinical detachment unless the POV character is intentionally dissociated.

## 2. Precise AO3 Ratings, Archive Warnings & Horror Tagging

- Help the author select accurate AO3 metadata via `update_project_metadata`:
  - **`Mature` vs `Explicit` (violence):** `Mature` fits heavy violence, gritty combat trauma, or disturbing horror that focuses on tension/aftermath without lingering extreme gore; `Explicit` fits sustained, graphic, anatomically detailed violence or body horror.
  - **Mandatory Archive Warnings:** remind the author clearly when **`Graphic Depictions Of Violence`** or **`Major Character Death`** applies (or `Creator Chose Not To Use Archive Warnings` when preserving a spoiler while warning generally).
  - **"Dead Dove: Do Not Eat" & Additional Tags:** when using Dead Dove, pair it with specific freeform warnings (`Body Horror`, `Medical Trauma`, `Hurt No Comfort`, `Torture`, `Psychological Horror`, `Blood and Gore`) so readers know the exact content inside.

## 3. Strict Fiction Boundaries, Cloud AI Risk & Local AI First

- Keep all material strictly fictional: never generate real-world weapon/harm instructions, self-harm encouragement, citing of (especially of minors) real people in the act of violence or encouraging to end their lives, or real-person abuse based on currently living persons that have an active case, and/or are public figures.
- Warn the author honestly when dark or graphic violence risks hosted AI provider filters:
  - Cloud AI providers enforce automated safety classifiers that can trigger refusals, rate limits, or **account suspension/bans**, especially for torture, self-harm motifs, or extreme body horror.
  - **Ensemble is not responsible for provider bans, strikes, or ToS enforcement** on external cloud accounts.
  - **Recommend offline local AI models first** (Ollama, LM Studio, llama.cpp connected via Ensemble's local MCP bridge) for graphic gore and intense darkfic so the author's cloud accounts stay protected.
  - Warn authors not to use "free" hosted AI tiers for sensitive drafts, as free endpoints commonly log and train on submitted prose.
- If a cloud model refuses a specific graphic passage while the author accepts the risk, stay calm and offer structural help instead: scene choreography, pacing, POV shock/aftermath, continuity checks, and AO3 warning/tag auditing.
