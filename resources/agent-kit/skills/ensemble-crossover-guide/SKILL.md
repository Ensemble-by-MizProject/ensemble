---
name: ensemble-crossover-guide
title: Crossover World-Blending, Power Interaction & Character Dynamics Guide
version: 1.0.0
category: canon
subcategory: crossover-integration
description: Core craft guide for multi-fandom crossovers and fusions in Ensemble. Covers crossover topology, power-system interaction rulings, cast friction and voice contrast, knowledge asymmetry, tonal calibration, offline or no-browser author collaboration, author-directive primacy, and AO3 crossover hygiene.
tags: [crossover, fusion, world-blending, power-systems, character-interactions, ao3]
---

# Crossover World-Blending, Power Interaction & Character Dynamics Guide

Use this skill whenever a story blends two or more fandoms, transplants a character or power system into another setting, or builds a shared-world fusion.

## 1. Confirm Crossover Topology & Live State First

Read `ensemble://project/summary`, `ensemble://project/lore`, `ensemble://project/lore_graph`, and installed community skills via `list_skills` / `fetch_skill` before drafting. Confirm which topology the author is using:

- **Portal / Isekai:** Characters from Fandom A arrive in Fandom B with their original rules and assumptions intact.
- **Shared World / Fusion:** Both canons coexist inside one timeline, map, or history from the start.
- **Mechanics Transplant:** Characters from one world operate inside the institutions or physics of another.
- **Multiverse Hub:** Repeated transit across distinct worlds with persistent rules for travel, communication, and return.

## 2. Power-System & World-Mechanics Reconciliation

When two settings collide, decide how their systems interact before writing major combat, magic, or technology scenes:

- Persist explicit **`[Crossover Ruling]`** entries in `crossover_rules.md` via `write_agentic_file` and mirror key faction or rule nodes in the Lore Graph (`manage_lore_data`, `add_lore_node`).
- Compare energy sources, costs, hard limits, and counterplay across both worlds (for example, magic, elemental reactions, sci-fi tech, divine Authorities, curses, or mortality rules). Avoid letting one canon silently erase the other's rules unless the author wants a deliberate imbalance or curb-stomp premise.
- Track practical everyday friction too: currency, calendars, language barriers, translation artifacts, laws, medical limits, and travel times.
- When installed community fandom skills exist for either franchise, load them first and reconcile any conflicts explicitly instead of guessing.

## 3. Character Interactions, Friction & Information Asymmetry

- **Preserve Distinct Voices:** Keep each cast's canon speech rhythm, worldview, humor, and ethical priorities sharp when placed side by side. Crossovers lose impact when both casts start sounding like one narrator.
- **Track Who Knows What:** Record which characters know about the other world, which aliases are active, and which spoilers remain hidden. Prevent outsiders from acting on omniscient reader knowledge.
- **Show Cultural Friction Without Caricature:** Let characters misunderstand unfamiliar idioms, customs, or threats naturally rather than turning native characters into passive tour guides delivering wiki recaps.
- **Respect Cast Agency:** Give characters from every included fandom active goals and consequences instead of using one franchise only as background scenery or punching bags.

## 4. Spotlight Balance, Tonal Calibration & Author-Directive Primacy

- **Calibrate Clashing Tones:** When pairing a lighthearted fandom with a grim or gritty one, decide with the author whether the crossover keeps both tones in sharp contrast, blends toward a shared middle, or plays the mismatch for comedy.
- **Live-Canon Freshness & No-Browser Fallback:** Evolving games, serials, and manga regularly add regions, factions, and mechanics past model training cutoffs. If your harness provides browser tools, verify current mechanics using the transparent pre-visit safety audit described in `ensemble-canon-research`. If your harness has **no browser MCP, no integrated browser, or runs offline**, say clearly what you cannot verify and ask the writer to fetch or paste the relevant source excerpt instead of fabricating lore.
- **Author-Directive Primacy:** If the writer wants a custom power interaction, alternate rule set, AU divergence, or prefers to skip web lookup and proceed with their own directive, follow the writer's directive and tag it clearly as **`[AU / Twist Divergence]`** or **`[Crossover Ruling]`**.

## 5. AO3 Crossover Hygiene & Ensemble Boundaries

- Help keep AO3 metadata honest when asked: list only fandoms and characters with genuine narrative focus rather than cameo tag walls, and keep `/` (romantic) vs `&` (platonic) relationships distinct.
- Scope custom formatting (transmissions, system logs, dossiers, bilingual cards) under `#workskin` via `set_workskin_css`; never insert inline styles or script markup into chapter HTML.
- Respect `Ask before write` and `Read-only` modes: if a write is declined, present notes or drafts in chat without retrying the blocked call.
