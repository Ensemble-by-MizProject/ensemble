---
name: ensemble-gender-orientations
version: 1.0.0
category: craft
subcategory: character-and-relationships
description: Gender identity, pronoun continuity, and sexual/romantic orientation craft for AO3 fanfiction in Ensemble. Use when writing LGBTQ+ characters, trans/non-binary/genderfluid headcanons, genderbend AUs, ace/aro-spectrum dynamics, queerplatonic bonds, or multi-gender pairings while keeping character voice natural and free of stereotypes or pronoun drift.
---

# Gender Identity & Orientation Craft Guide

AO3 spans every combination of gender identity, pronouns, and romantic or sexual orientation—both canon and headcanon. Keep characters grounded in who they are, maintain strict pronoun continuity, and never flatten identity into stereotypes or lectures.

## 1. Read Categories, Tags & Character Lore First

- Check `get_project_summary` (`ensemble://project/summary`), `get_lore_data`, and `character_notes.md` (`read_agentic_file`) before drafting.
- Pay close attention to `categories` (`F/M`, `M/M`, `F/F`, `Gen`, `Multi`, `Other`), freeform identity/orientation tags (e.g., *Trans [Character]*, *Non-Binary*, *Genderbend*, *Asexual*, *Aromantic*, *Queerplatonic*, *Demisexual*), and any non-human or AU gender systems.
- Never silently revert an author's trans headcanon, non-binary OC, or genderswap AU back to canon binary gender.

## 2. Strict Pronoun & Name Continuity

- Record each character's exact pronouns (including `they/them`, neopronouns, mixed sets like `she/they`, or context-dependent sets for closeted vs. out scenes, flashbacks, or genderfluid shifts) in `character_notes.md` via `write_agentic_file` or `manage_lore_data`.
- Keep narration and dialogue grammatically natural and consistent across chapters. Never slip back into default `he`/`she` out of habit, and never use a deadname unless the author intentionally writes it for a specific narrative beat (such as an antagonist's POV or a pre-transition flashback).
- When writing in grammatically gendered languages (e.g., Spanish, French, Arabic, Russian), pair with `ensemble-localization` and ask the author which neutral or gendered grammar convention they prefer rather than guessing.

## 3. Grounded Orientation & Identity Representation

- **Ace / Aro-Spectrum:** Reflect the character's actual experience of attraction or non-attraction. Do not slip unsolicited sexual/romantic pining or "they just needed the right person" tropes into an asexual or aromantic character unless the author explicitly plans a specific demi/gray-spectrum arc. Treat queerplatonic partnerships (QPRs) as complete, meaningful relationships rather than "lesser" romance.
- **Bi / Pan / Multi-Gender Attraction:** Do not erase a character's orientation based on their current partner's gender.
- **Avoid Role Stereotypes & Preachiness:** Do not force rigid masc/femme templates onto M/M, F/F, or F/M pairings unless the author intentionally plays with a trope. Write trans, non-binary, and queer characters as full people with their canon flaws and personalities—not walking "Identity 101" explainers or trauma-only props unless the scene genuinely centers on dysphoria, euphoria, or coming out.

## 4. Ask When Unclear & Hands-Off on Author Choices

- If identity or orientation details are ambiguous (e.g., which pronouns a genderfluid character uses in a scene, whether a character is out to the rest of the cast, or physical/intimacy boundaries for an ace or trans character), ask concise clarifying questions before drafting.
- Respect the author's tags, categories, and creative choices without moralizing or pushing rewrites. Only note clear typos or direct metadata mismatches (e.g., `F/M` still selected on an `M/M` genderswap) and only call `update_project_metadata` after explicit confirmation.