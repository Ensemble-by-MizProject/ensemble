---
name: ensemble-rtl-cjk
version: 1.0.0
category: publishing
subcategory: html-and-accessibility
description: Right-to-Left (Arabic, Hebrew, Persian, Urdu) and CJK (Chinese, Japanese, Korean) formatting, punctuation, and typography rules for AO3 fanfiction in Ensemble. Use when drafting, translating, or editing RTL or CJK chapters, bilingual/mixed-script scenes, furigana/ruby annotations, or `#workskin` directional styling.
---

# RTL & CJK Typography & AO3 Formatting Guide

Right-to-Left (RTL) and CJK scripts break easily when treated like Latin prose or formatted with non-AO3 HTML. Follow script-native conventions and keep all directional/typographic styling AO3-safe.

## 1. RTL Directionality & `#workskin` Rules (Arabic, Hebrew, Persian, Urdu)

- **No Raw `dir` or Inline `style` Attributes:** AO3 and Ensemble's HTML whitelist strip `dir`, `lang`, and inline `style="..."` from chapter HTML. Define directional classes in `set_workskin_css` instead (e.g., `#workskin .rtl { direction: rtl; text-align: right; }` for RTL blocks and `#workskin .rtl-inline { direction: rtl; unicode-bidi: isolate; }` / `#workskin .ltr-inline { direction: ltr; unicode-bidi: isolate; }` for mixed-script spans).
- **Set Work Language Metadata:** For full RTL works, offer to set the project's language via `update_project_metadata` so AO3 applies native RTL page alignment automatically.
- **Guard Bidi Boundaries:** Watch for trailing punctuation, quotes, parentheses, and numbers flipping to the wrong side when mixing RTL and Latin text. Wrap embedded opposite-direction phrases in dedicated `#workskin` spans so the browser isolates them cleanly.
- **Script-Native Punctuation & Joining:** Use native punctuation in RTL prose (e.g., Arabic `،`, `؛`, `؟`) instead of ASCII `,`, `;`, `?`. Never split connected Arabic/Persian/Urdu words mid-word with `<em>` or `<span>` tags, which breaks cursive letter joining.
- **Intentional Diacritics:** Preserve the author's diacritic style (Arabic *harakat/tashkil*, Hebrew *niqqud*). Use them deliberately for disambiguation, poetry, or emphasis rather than stripping or over-marking every word.

## 2. CJK Punctuation, Spacing & Script Consistency (Chinese, Japanese, Korean)

- **Use Full-Width Punctuation for Chinese & Japanese:** Keep native punctuation (`。`, `、`, `，`, `！`, `？`, `……`, `——`) consistent instead of leaking ASCII `,`, `.`, or `...` into CJK prose.
- **Match Regional Quotation Marks:**
  - **Japanese & Traditional Chinese:** Use corner brackets `「…」` and nested `『…』` by default unless the author prefers otherwise.
  - **Simplified Chinese:** Use curly quotes `“…”` and `‘…’`.
  - **Korean (Hangul):** Preserve natural word spacing (*ttwieosseugi*) and standard half-width punctuation (`.`, `,`, `?`, `!`, `"…"`). Never strip Korean word spaces or insert artificial spaces between Chinese/Japanese characters.
- **Traditional vs. Simplified Chinese:** Keep character set and regional vocabulary strictly consistent across the entire work (Mainland vs. Taiwan/Hong Kong usage) with zero accidental script mixing.
- **Avoid Synthetic CJK Italics:** Slanted `<em>` text often renders poorly in CJK fonts. Prefer `#workskin` emphasis marks (e.g., `text-emphasis` dots/sesame for *bouten*) or native punctuation/bolding when the author wants emphasis in CJK prose.

## 3. Furigana & `<ruby>` Annotations

- Ensemble's AO3 whitelist supports `<ruby>`, `<rt>`, and `<rp>`. Format ruby cleanly as `<ruby>base<rt>reading</rt></ruby>` (or include `<rp>(</rp>...<rp>)</rp>` when raw fallback parentheses are requested).
- Use `<ruby>` purposefully—for uncommon kanji, character name readings, pinyin/bopomofo notes, or stylistic *ateji* double-meanings—rather than annotating every common word.

## 4. Layout Hygiene, Validation & Persistence

- Never insert manual `<br>` line breaks to force visual wrapping; let AO3 and the reader's viewport wrap lines naturally.
- Run `get_problems` after RTL/CJK HTML or `#workskin` updates to catch stripped attributes or malformed `<ruby>`/`<span>` nesting.
- Record the project's script conventions (quotation style, Traditional vs. Simplified, furigana policy, `#workskin` directional classes) in `localization.md` via `write_agentic_file` so later chapters stay consistent.