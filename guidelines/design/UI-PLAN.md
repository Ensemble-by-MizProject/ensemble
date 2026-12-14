# AO3 Ensemble UI Rework & Tauri v2 Design Plan

**Design Read:** Desktop creative writing studio for Archive of Our Own (AO3) fanfiction authors, built in an Editorial Material 3 style (AO3 Reversi Dark and Paper Light), set to **ENERGY 2 / RHYTHM 2 / MOTION 2**.

**Design Intent:** Replace the fractured GTK4/Libadwaita shell in `crates/ensemble-app/` with a cohesive, accessible, keyboard-first Editorial Material 3 interface built for Tauri v2, unifying custom frameless windowing, rounded iconography, live AO3 styling, and resilient workspace states without breaking the six decoupled Rust backend crates.

---

## 1. Context, Rationale & Visual Direction (R-31)

Every visual and architectural choice below has a single, explicit purpose anchored to the product domain (long-form fanfiction authoring, AO3 HTML/CSS editing, and local-first publishing):

| Decision Axis | Choice | One-Line Rationale (Anti-Slop R-31) |
|---|---|---|
| Visual Language | Editorial Material 3 (`AO3 Reversi Dark` + `Paper Light`) | Grounds the app in literary typesetting and AO3's native Reversi identity while preserving Material 3 tonal elevation and interaction clarity. |
| Brand Accent | AO3 Crimson `#990000` (fills) + Lifted Crimson `#F07A7A` (dark text/focus) | Preserves recognizable AO3 heritage while fixing the low contrast of raw `#990000` on dark surfaces (6.90:1 with `#F07A7A`). |
| Typography | `Plus Jakarta Sans` (UI), `Literata` (manuscript), `IBM Plex Mono` (HTML/CSS) | Separates navigation chrome, long-form reading comfort, and tag/stylesheet editing by functional role rather than defaulting to one generic font. |
| Windowing | Custom 40px frameless Tauri titlebar (`decorations: false`) | Eliminates rigid GTK4/Libadwaita HeaderBar constraints, supports `data-tauri-drag-region`, and embeds project switching, preview, and diagnostics cleanly. |
| Iconography | `Material Symbols Rounded` (20px UI, 17px toolbar, 14px status) | Replaces the split between GNOME symbolic icons and raw Unicode emoji with one soft-terminal, accessible glyph system. |
| Radius Hierarchy | `4px` tags, `6px` toolbar buttons, `10px` inputs/rows, `14px` windows/popovers, `9999px` primary CTAs | Encodes control hierarchy visually so inputs, containers, and primary actions remain distinct instead of turning every element into a pill (R-11). |
| Liveliness Dials | `ENERGY 2 / RHYTHM 2 / MOTION 2` | Keeps the writing canvas calm and distraction-free while using purposeful state transitions and Material 3 Expressive loading/wavy progress strictly during active waits (static fallback under `prefers-reduced-motion: reduce`). |

---

## 2. Design Tokens & Foundations

All color pairings below were verified mathematically against WCAG 2.2 AA (`4.5:1` minimum for normal text, `3.0:1` minimum for large text and non-text UI boundaries/focus indicators) using `contrast-check.py`.

### 2.1 Semantic Color Tokens (`Reversi Dark` & `Paper Light`)

| Semantic Token | CSS Variable | Reversi Dark | Dark AA Ratio | Paper Light | Light AA Ratio | Usage Scope |
|---|---|---|---|---|---|---|
| `color/surface/base` | `--color-surface-base` | `#141213` | Ground | `#FAF7F4` | Ground | Manuscript canvas, inputs, base tracks |
| `color/surface/container` | `--color-surface-container` | `#1E1B1C` | Surface | `#F1EBE5` | Surface | Custom titlebar, chapter sidebar, toolbars, status bar |
| `color/surface/container-high` | `--color-surface-container-high` | `#272325` | Surface | `#E8DFD7` | Surface | Hover fills, secondary chips, track backgrounds |
| `color/surface/elevated` | `--color-surface-elevated` | `#2F2A2C` | Surface | `#FFFFFF` | Surface | Dropdown menus, popovers, dialogs, toasts |
| `color/text/primary` | `--color-text-primary` | `#EFEAE6` | 15.62:1 (on base) / 14.31:1 (container) | `#1D191A` | 16.31:1 (on base) / 14.72:1 (container) | Headings, active labels, prose body |
| `color/text/secondary` | `--color-text-secondary` | `#B5ACA7` | 8.37:1 (on base) / 7.67:1 (container) | `#5C5255` | 7.04:1 (on base) / 6.98:1 (container) | Metadata, word counts, resting icons |
| `color/accent/primary` | `--color-accent-primary` | `#990000` | 8.50:1 (with `#FFF8F7`) | `#990000` | 8.92:1 (with `#FFFFFF`) | Primary filled CTA buttons, brand mark |
| `color/accent/primary-hover` | `--color-accent-primary-hover` | `#B31B1B` | 6.48:1 (with `#FFF8F7`) | `#7A0000` | >9:1 (with `#FFFFFF`) | Primary CTA hover/pressed state |
| `color/accent/on-primary` | `--color-accent-on-primary` | `#FFF8F7` | 8.50:1 | `#FFFFFF` | 8.92:1 | Text and icons on `#990000` primary fills |
| `color/accent/text` | `--color-accent-text` | `#F07A7A` | 6.90:1 (on base) / 6.32:1 (container) | `#990000` | 8.36:1 (on base) / 7.54:1 (container) | Links, CSS class names, active sidebar bar |
| `color/accent/tonal-bg` | `--color-accent-tonal-bg` | `#421C1E` | Tonal | `#F8E0DF` | Tonal | Active chapter row, active tab pill, tonal buttons |
| `color/accent/on-tonal` | `--color-accent-on-tonal` | `#FFDAD8` | 11.49:1 | `#6E0B0B` | 9.74:1 | Text and icons inside tonal containers |
| `color/border/subtle` | `--color-border-subtle` | `#363032` | Structural | `#DDD3CB` | Structural | Pane dividers, window borders, hairline rules |
| `color/border/outline` | `--color-border-outline` | `#786E71` | 3.47:1 (non-text PASS) | `#7A6F72` | 4.09:1 (non-text PASS) | Input outlines, outlined button borders |
| `color/focus/ring` | `--color-focus-ring` | `#F07A7A` | 6.32:1 (non-text PASS) | `#990000` | 8.36:1 (non-text PASS) | 2px keyboard `:focus-visible` ring |
| `color/status/success` | `--color-status-success` | `#6EE7A0` | 11.07:1 (container) | `#157347` | 5.50:1 (base) | Saved indicator, clean diagnostics, MCP online |
| `color/status/warning` | `--color-status-warning` | `#FBBF4D` | 10.30:1 (container) | `#925400` | 5.64:1 (base) | Dirty indicator, HTML lint warnings |
| `color/status/danger` | `--color-status-danger` | `#F87171` | 6.18:1 (container) | `#B91C1C` | 6.06:1 (base) | Validation errors, destructive actions, save failures |

*Note on additional themes in `ensemble-theme`:* `OLED Darker` (`#000000` base, `#0A0A0C` container, `#141418` container-high) and `MaterialYou` (runtime wallpaper accent mapped onto tonal neutral tokens) remain supported via the Theme Switcher popover and must pass the same 4.5:1 text / 3.0:1 boundary thresholds before shipping.

### 2.2 Typography Scale

| Role | Font Family | Size | Weight | Line Height | Usage |
|---|---|---|---|---|---|
| Display / Sheet Title | `Plus Jakarta Sans` | `24px` | `SemiBold (600)` | `32px` | Design headers, Welcome screen, empty state titles |
| Section Heading | `Plus Jakarta Sans` | `16px` | `SemiBold (600)` | `22px` | Dialog group headers, panel titles |
| UI Body / Control | `Plus Jakarta Sans` | `13px` | `Medium (500)` | `18px` | Menu items, inputs, form labels, buttons |
| Compact Toolbar / Meta | `Plus Jakarta Sans` | `12px` | `Medium (500)` | `16px` | Titlebar pills, chapter titles, tabs |
| Caption / Status | `Plus Jakarta Sans` | `11px` | `Medium (500)` | `14px` | Word counts, save status, helper hints |
| Manuscript Chapter H1 | `Literata` | `22px - 24px` | `SemiBold (600)` | `30px` | Chapter heading inside the Rich Text canvas |
| Manuscript Prose | `Literata` | `16px` | `Regular (400)` | `26px` (`1.625`) | Long-form drafting measure (`max-width: 65ch`) |
| Code / Raw HTML / CSS | `IBM Plex Mono` | `13px` | `Regular (400)` | `20px` (`1.54`) | CodeMirror 6 HTML and Work Skin CSS editors |
| Technical Meta / Shortcuts | `IBM Plex Mono` | `11px` | `Regular / Medium` | `14px` | Keyboard shortcuts (`Ctrl+S`), CSS class names, MCP port |

### 2.3 Spacing, Radii & Elevation

- **Spacing Scale (`--space-*`):** `xs: 4px` (icon-to-label gap), `sm: 8px` (toolbar and chip spacing), `md: 12px` (menu rows and list padding), `lg: 16px` (panel padding), `xl: 24px` (card/section gaps), `2xl: 32px` (canvas margins).
- **Radius Scale (`--radius-*`):** `xs: 4px` (inline code tags), `sm: 6px` (28px toolbar buttons, titlebar chips), `md: 10px` (inputs, chapter rows, segmented tab track, toasts), `lg: 14px` (desktop window shell, elevated popovers, dialogs), `full: 9999px` (primary filled CTAs and compact status pills only).
- **Elevation:** Flat tonal surfaces (`base`, `container`, `container-high`) for the workspace; `elevation-2` shadow (`0 8px 24px rgba(0,0,0,0.45)` dark / `rgba(0,0,0,0.14)` light) reserved strictly for elevated floating layers (dropdowns, popovers, dialogs, and toast notifications).

### 2.4 Ready-to-Use CSS Custom Properties

```css
:root,
[data-theme="reversi"] {
  --color-surface-base: #141213;
  --color-surface-container: #1E1B1C;
  --color-surface-container-high: #272325;
  --color-surface-elevated: #2F2A2C;
  --color-text-primary: #EFEAE6;
  --color-text-secondary: #B5ACA7;
  --color-accent-primary: #990000;
  --color-accent-primary-hover: #B31B1B;
  --color-accent-on-primary: #FFF8F7;
  --color-accent-text: #F07A7A;
  --color-accent-tonal-bg: #421C1E;
  --color-accent-on-tonal: #FFDAD8;
  --color-border-subtle: #363032;
  --color-border-outline: #786E71;
  --color-focus-ring: #F07A7A;
  --color-status-success: #6EE7A0;
  --color-status-warning: #FBBF4D;
  --color-status-danger: #F87171;
  --elevation-overlay: 0 8px 24px rgba(0, 0, 0, 0.45);
}

[data-theme="paper-light"] {
  --color-surface-base: #FAF7F4;
  --color-surface-container: #F1EBE5;
  --color-surface-container-high: #E8DFD7;
  --color-surface-elevated: #FFFFFF;
  --color-text-primary: #1D191A;
  --color-text-secondary: #5C5255;
  --color-accent-primary: #990000;
  --color-accent-primary-hover: #7A0000;
  --color-accent-on-primary: #FFFFFF;
  --color-accent-text: #990000;
  --color-accent-tonal-bg: #F8E0DF;
  --color-accent-on-tonal: #6E0B0B;
  --color-border-subtle: #DDD3CB;
  --color-border-outline: #7A6F72;
  --color-focus-ring: #990000;
  --color-status-success: #157347;
  --color-status-warning: #925400;
  --color-status-danger: #B91C1C;
  --elevation-overlay: 0 8px 24px rgba(0, 0, 0, 0.14);
}
```

---

## 3. Iconography System (`Material Symbols Rounded`)

The legacy GTK4 implementation mixed GNOME `*-symbolic` icons (which break across OSes and had a case-sensitivity bug `"document-Revert-symbolic"` in `task_mgr.rs:320`) with raw Unicode emoji in tab and toolbar labels. The Tauri rework unifies all UI glyphs on **Material Symbols Rounded** (`opsz=20`, `wght=400`, `GRAD=0`, `ROND=100`).

### 3.1 Legacy-to-Rounded Icon Mapping

| Functional Role | Legacy GTK4 Icon / Label | Material Symbols Rounded Ligature | Size | Accessibility Rule |
|---|---|---|---|---|
| App Menu | `open-menu-symbolic` | `menu` | `18px` | `aria-label="Open application menu"` |
| Welcome / Home | `go-home-symbolic` | `home` | `18px` | `aria-label="Return to welcome screen"` |
| Open Project | `document-open-symbolic` | `folder_open` | `18px` | Paired with text or `aria-label` |
| Save Project | `document-save-symbolic` | `save` | `17px` | `aria-label="Save project"` |
| Preferences / Properties | `preferences-system-symbolic` | `tune` | `18px` | Paired with label in menu/sidebar |
| Theme Dark / Light | `weather-clear-night-symbolic` / `weather-clear-symbolic` | `dark_mode` / `light_mode` | `17px` | `aria-label="Switch appearance theme"` |
| Window Controls | Native GTK titlebar buttons | `minimize`, `crop_square`, `close` | `16px` | Explicit `aria-label` per window control |
| Rich Text Mode | Pen emoji tab prefix | `edit_note` | `15px` | `aria-hidden="true"` inside labeled tab |
| Raw HTML Mode | Tag emoji tab prefix | `code` | `15px` | `aria-hidden="true"` inside labeled tab |
| Work Skin CSS Mode | Palette emoji tab prefix | `brush` | `15px` | `aria-hidden="true"` inside labeled tab |
| Live Preview Toggle | `view-dual-symbolic` | `visibility` | `15px` | `aria-pressed` on toggle chip |
| Copy AO3 HTML | `edit-copy-symbolic` | `content_copy` | `14px` | Paired with `"Copy AO3 HTML"` label |
| Find / Replace | Missing in GTK4 `window.rs` | `find_in_page` | `15px` | Paired with `"Find  Ctrl+F"` |
| Rich Formatting | `<b>`, `<i>`, `<u>`, `<s>`, `H1`, quote, link/img/rule emoji | `format_bold`, `format_italic`, `format_underlined`, `strikethrough_s`, `title`, `format_quote`, `format_list_bulleted`, `format_list_numbered`, `link`, `image`, `horizontal_rule`, `palette`, `format_clear` | `17px` | `aria-label` + shortcut tooltip + `aria-pressed` on active formats |
| Chapters & Lists | `list-add-symbolic`, `list-remove-symbolic`, `view-list-symbolic`, `view-more-symbolic` | `add`, `remove`, `drag_indicator`, `view_list`, `more_horiz`, `chevron_right`, `keyboard_arrow_down`, `search` | `16px - 18px` | Explicit `aria-label` on icon-only controls |
| Status & Ecosystem | Check/warning/green-dot/puzzle emoji, `utilities-system-monitor-symbolic`, `network-server-symbolic` | `check_circle`, `warning`, `error`, `info`, `extension`, `monitoring`, `hub`, `history` | `14px - 18px` | Always paired with readable status text (never color or icon alone) |

---

## 4. Component Specifications

### 4.1 Custom Frameless Tauri Window Titlebar
- **Anatomy:** `40px` fixed height horizontal flex bar with `surface/container` background, `1px` bottom border (`border/subtle`), `12px` left padding, `10px` right padding.
  - **Left cluster:** Menu button (`28x28px`), `[E]` monogram mark (`22x22px` geometric placeholder awaiting confirmation of `resources/icon.png`), clickable Project Switcher pill (`Harbor Rain.ao3proj` + optional static dirty dot + `keyboard_arrow_down`), and quick Save icon button.
  - **Center region:** `flex: 1` `data-tauri-drag-region` holding the active chapter title (`Chapter 2: Low Tide`) when space permits (`min-width >= 900px`).
  - **Right cluster:** Preview toggle (`aria-pressed`), `Copy AO3 HTML` action, Diagnostics chip (`0 Problems` or `N Warnings`), Theme toggle, `1px x 18px` vertical divider, and custom `28x28px` window controls (`Minimize`, `Maximize/Restore`, `Close`).
- **States:**
  - *Active Clean:* Full contrast chrome, `0 Problems` green check icon.
  - *Dirty + Warnings:* Static amber dot inside project pill, tonal crimson highlight on Save icon, warning-colored diagnostic chip.
  - *Window Unfocused:* Chrome elements step down to `0.65` opacity (still interactive on click, visually communicates background window).
  - *Close Hover:* Soft `tonal-bg` pill with `accent/text` glyph (no harsh full-red bar on rest).
- **Keyboard & Pointer Behavior:** Double-click on drag region toggles maximize (`appWindow.toggleMaximize()`). Interactive buttons inside the titlebar must explicitly omit `data-tauri-drag-region` (or stop drag propagation) so clicks never accidentally initiate a window drag.

### 4.2 Dropdowns, Menus & Popovers
All floating menus use `surface/elevated`, `1px solid border/subtle`, `radius/lg` (`12px - 14px`), and `--elevation-overlay`.
1. **Main App Menu Dropdown (`244px` wide):** Grouped commands (`New`, `Open`, `Save`, divider, `Project Properties`, `Chapter Manager`, `Task Manager`, `Plugins`, divider, `Preferences`, `Help Guide`) with left `16px` rounded icon and right-aligned `IBM Plex Mono` shortcut hint. Supports `ArrowUp`/`ArrowDown` roving focus, `Home`/`End`, `Enter`/`Space` activation, and `Escape` close returning focus to the trigger button.
2. **Theme & Surface Switcher Popover (`224px` wide):** `role="radiogroup"` options (`Follow System`, `Paper Light`, `AO3 Reversi`, `OLED Darker`) with miniature color preview swatch, label, and `check_circle` on the active option.
3. **Work Skin CSS Class Picker (`272px` wide):** Segmented `<span> Inline` vs `<div> Block` mode switcher, search input (`Filter CSS classes...`) with instant client-side filtering, scrollable class list showing monospace class selector + plain-language description, and `+ Add custom class` footer button.
4. **Select / ComboBox (`AO3 Rating`):** Native-compatible accessible listbox button with `Default`, `Hover`, `Focus-Visible` (`2px solid --color-focus-ring`), `Open` dropdown list, `Error` (`1.5px solid --color-status-danger` + `error` icon + recovery message underneath), and `Disabled` (`opacity: 0.42`, `cursor: not-allowed`).

### 4.3 Material 3 Buttons & Formatting Toolbar
- **Button Variants:** `Filled Primary` (`#990000`, `radius/full`, reserved for primary confirmation CTAs), `Tonal` (`accent/tonal-bg`, `radius/md`, secondary emphasis and active toggles), `Outlined` (`border/outline`, `radius/md`), `Text` (`transparent`, hover `container-high`), and `Icon Button` (`28x28px` / `32x32px`, `radius/sm`).
- **Required Interactive States:** Every enabled button displays `cursor: pointer`, distinct `:hover`, `:active` (subtle `scale(0.98)` only when `prefers-reduced-motion: no-preference`), `:focus-visible` (`2px` high-contrast ring with `2px` offset), and `:disabled` (`opacity: 0.42`, `cursor: not-allowed`, click ignored).
- **Rich Text Formatting Toolbar:** Grouped clusters (`B I U S` | `Heading, Blockquote` | `Bullet, Numbered` | `Link, Image, Scene Break` | `Work Skin Picker` | `Clear Format`, `Overflow`). Wraps cleanly or collapses secondary items into the `more_horiz` overflow popover on narrow panes (`< 680px`) rather than forcing awkward mouse-wheel horizontal scroll hacks.

### 4.4 Inputs, Editor Tabs, Chapter Sidebar, Status Bar & Resilience States
- **Text Inputs:** Always paired with a visible `<label for>` above the field (never placeholder-only). Includes `Default`, `Focus-Visible` (`2px` focus ring), `Filled`, `Error` (inline icon + specific fix instruction), and `Disabled`.
- **Segmented Editor Mode Tabs:** `role="tablist"` (`Rich Text`, `Raw HTML`, `Work Skin CSS`) inside a `surface/base` track (`radius/md`). Supports `ArrowLeft`/`ArrowRight` tab switching and preserves editor scroll and cursor state when switching modes (removing GTK4's `unload_inactive_tabs()` buffer-wipe hack).
- **Chapter Sidebar (`240px` default, collapsible):** Active item displays BOTH a `3px` crimson vertical pill bar on the left AND `accent/tonal-bg` + `SemiBold` text so active state remains visible even when collapsed to compact icon mode. Includes explicit **Empty State** (`No chapters in this work yet` + `Create Chapter 1`).
  - *Zero Dead Space on Resting Rows:* Never reserve permanent horizontal flex space for hover-only action buttons (which prematurely truncates chapter titles and leaves empty right-hand gaps on non-hovered rows). At rest, chapter titles (`flex: 1; min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis`) must span 100% of the row's inner width, and metadata must stay on one compact line (e.g. `11,814 words · offloaded`).
  - *Hover / Focus-Within Overlay Actions (No Text Reflow):* On `:hover` or `:focus-within`, reveal row actions as a right-anchored overlay (`position: absolute; right: 6px;`) with a subtle left-fade gradient matching the row's hover/active surface (`linear-gradient(90deg, transparent, var(--row-bg) 16px)`) so chapter text never shifts or wraps when hovering.
  - *Action Density Cap (Max 2 Inline Controls):* Do not crowd 4 icon buttons (`up`, `down`, `edit`, `delete`) directly onto a 240px row. Reveal at most a compact quick-action pill (e.g. `more_horiz` context menu trigger, optionally paired with a left `drag_indicator` handle), placing `Rename`, `Move Up`, `Move Down`, `Duplicate`, and `Delete` (with Undo toast) inside the elevated row menu (and supporting `Alt+ArrowUp` / `Alt+ArrowDown` keyboard reordering). On touch/coarse pointers (`@media (hover: none)`), keep the single `more_horiz` trigger visible at low emphasis so actions remain discoverable without hover.
- **Bottom Status Bar (`28px`):** Displays chapter word count, total work word count, explicit save status (`Saved` / `Unsaved changes`), cursor position (`Ln X, Col Y`), active plugin count/name, and non-pulsing MCP server status (`MCP :26303` / `MCP Offline`).
- **Resilience States (R-27):**
  - *Inline Diagnostics Banner:* Collapsible bar showing warning count, plain-language summary, and direct `Jump to line` action.
  - *Undo Toast:* Non-blocking elevated toast for destructive chapter actions (`Deleted Chapter 4` + `Undo` button) and clipboard confirmations.
  - *Empty / Loading / Error Cards:* Every async or data-driven view (Chapters, Snapshots, Plugins, Diagnostics) implements explicit cause-and-action Empty, Loading (with visible text label, not bare spinner), and Error recovery states.

### 4.5 Split Pill Buttons, Rich Contextual Popovers & Collapsible Menus
Inspired by Google Workspace split/contextual patterns (`2C · Split Menus, Collapsible & M3 Loading`, `14:2`), rendered in both `AO3 Reversi Dark` and `Paper Light`:
1. **Split Pill Trigger + Action Menu (`[Copy AO3 HTML | v]`, `[Reset Defaults | v]`, `[Install | v]`):**
   - Left segment triggers the primary action immediately; `1px` vertical divider (`28%` opacity of foreground token) separates the right chevron button (`aria-haspopup="menu"`, `aria-expanded`) which opens a compact `surface/elevated` menu (`radius/lg`, `--elevation-overlay`) with secondary exports/options and a quiet status footer (`Sanitizer: AO3 Strict Mode`).
2. **Icon-Chevron Pill Trigger + Rich Contextual Card Popover (`[hub v]`, `[history v]`):**
   - Rounded capsule trigger opening a `surface/elevated` popover (`290px` max width) containing a section heading (`Local Agents & MCP` / `Chapter Snapshots`), an embedded `surface/container` tonal status well (honestly communicating empty/disconnected state), a `1px` hairline divider, and contextual action rows (`Copy MCP Endpoint`, `Create New Snapshot`, `Compare Revision Diff`).
3. **Collapsible Workspace Rail & Accordion Navigation:**
   - **Collapsed Icon Rail (`56px` wide):** Expand toggle (`menu_open`) at top, `40x36px` icon destinations (`Chapters`, `Work Skin`, `Snapshots`, `Plugins`, `Settings`), preserving the `3px` crimson vertical bar + `accent/tonal-bg` active indicator even when collapsed, and showing elevated shortcut tooltips on hover/focus (`Work Skin CSS  Ctrl+3`).
   - **Expanded Accordion Sidebar (`240px - 280px` wide):** Collapsible section headers (`Chapters (4)`, `Work Tools`, `Lore & Notes (9)`, `Export & Skins`) with rotating `chevron_right` / `keyboard_arrow_down` glyphs and `aria-expanded` state.

### 4.6 Material 3 Expressive Loading & Wavy/Flat Progress Indicators
Following `m3.material.io/components/loading-indicator` and `m3.material.io/components/progress-indicators` (`2C`, `14:2`):
1. **M3 Expressive Shape-Morphing Loading Indicator (short waits under 5 seconds):**
   - **Geometry:** `48dp` outer circular container (`accent/tonal-bg`) housing a `38dp` active shape (`accent/on-tonal`) or `38dp` uncontained shape (`accent/text` dark / `accent/primary` light).
   - **Morph Sequence:** Smooth continuous rotation and interpolation through 6 rounded polygons (`Soft Burst -> 7-Sided Cookie -> 4-Leaf Clover -> Squircle Pill -> 9-Sided Cookie -> Soft Pentagon`).
   - **Reduced Motion:** Under `@media (prefers-reduced-motion: reduce)`, halts rotation/morphing and displays a static `7-Sided Cookie` glyph alongside descriptive wait text.
2. **M3 Expressive Linear & Circular Progress Indicators (Flat & Wavy):**
   - **Linear Determinate Flat (`4dp` stroke):** Rounded active bar + `6px` track gap + flat background track (`border/subtle`) + **`4dp` trailing Stop Indicator circle** (mandatory WCAG non-text contrast boundary marker when track contrast `< 3:1`).
   - **Linear Determinate Wavy / Squiggly (`4dp` rounded sine path, `3px` amplitude, `24px` wavelength):** Used for active long-running operations (plugin installation, AO3 export, snapshot packaging) with `6px` gap, flat remainder track, and `4dp` Stop Indicator dot.
   - **Linear Indeterminate Wavy & Circular Determinate Flat/Wavy (`48dp`):** Smooth circular arc (`r = 18`) and wavy circular arc (`r(theta) = 18 + 1.8*sin(10*theta)`) with `4dp` rounded stroke caps and track separation gap.

### 4.7 Full Application Screen Specifications

#### 4.7.1 Main Menu / Welcome Screen (`3C · Main Menu (Welcome)`, `16:2`)
- **Shell (`1440x900`):** Custom `40px` Tauri titlebar (`[E] Ensemble`, centered `Welcome`, right `[MCP :26303 v]` rich pill trigger, theme toggle, window controls) + `28px` status footer.
- **2-Column Editorial Card (`1060px` max width, centered):**
  - **Left Column:** `44x44px` `[E]` mark, `Literata 28px Bold` title, time-aware greeting, **Sample Recent Projects** list (`Harbor Rain.ao3proj`, `Glass Lanterns.ao3proj`, `Station Nine Draft.ao3proj` with chapter/word counts), and a dismissible **Editorial Tip** card (`Next tip` + `Close`).
  - **Right Column:** Primary filled `#990000` launcher card (`New Project  Ctrl+N`) stacked above tonal/outlined action cards (`Open Project...  Ctrl+O`, `Settings & Themes  Ctrl+,`, `Installed Plugins`, `Plugin Marketplace`).

#### 4.7.2 Settings & Preferences (`3D · Settings & Preferences`, `17:2`)
- **Shell (`1280x840`):** Custom `40px` Tauri titlebar (`<- Back to Editor`, `Settings & Preferences`, `Search settings...` pill input, theme toggle, window controls).
- **2-Column Layout:** Collapsible `240px` Category Rail (`Appearance & Theme` [active with 3px crimson pill], `Editor & Linting`, `AO3 Preview & Skins`, `AI & MCP Server`, `Plugins & Security`, `Keyboard Shortcuts`) paired with a structured content pane:
  1. **Theme & Surface Mode (`ensemble-theme` wired):** 4 visual mini-preview cards (`Follow System`, `Paper Light`, `AO3 Reversi` [active `2px` `#F07A7A` ring + `check_circle`], `OLED Darker`).
  2. **Manuscript Typography & Editor:** Select dropdowns (`Manuscript Prose Font: Literata`, `HTML / CSS Code Font: IBM Plex Mono`, `Prose Font Size: 16 px`) + Material 3 switches (`Auto-Format AO3 HTML on Save`, `Highlight AO3 Tag Errors Inline`, `Preserve Scroll & Cursor Across Mode Tabs`).
  3. **AI & Embedded MCP Server:** Endpoint copy chip (`ws://127.0.0.1:26303`), server toggle switch, `Install MCP Client Config` tonal CTA, and `[Reset Defaults | v]` split pill button.

#### 4.7.3 Download-Only Marketplace (`3E` Plugins, `3F` Detail & Reviews, `3G` Skills)
*Built and visually verified in FigCraft (`03 · App Screens & Mockups`). Local installed management (`Manage Installed`) is separated from the download-only Marketplace:*

- **Separation of Concerns:** The Marketplace only handles browsing, inspecting GitHub sources, reading/posting reviews, and downloading packages (`Plugins (.er)` and `Skills`). Managing, configuring, enabling, or removing already-installed items lives behind the **`Manage Installed`** titlebar shortcut.
- **`3E · Marketplace (Plugins)` (`1360x860`):**
  - **Titlebar & Footer:** Custom `40px` Tauri titlebar (`<- Back to Editor`, `Marketplace`, right `Manage Installed` pill, `Sign In` pill, `[Sandbox Active v]`, theme toggle, window controls) + `34px` footer (`Marketplace · Browse freely · Sign in to post reviews` + `22px` M3 morphing cookie indicator `Syncing plugin index...`).
  - **Controls & Security Notice:** Segmented tabs (`Plugins (.er)` [active] | `Skills`), plugin search input, `[Install Local .er | v]` split pill, category chips (`All Plugins`, `Formatting`, `AO3 Export`, `Lore & Notes`, `Work Skins`), and the `Sandboxed .er Runtime Active` banner (`ensemble-plugin-engine` `#![forbid(unsafe_code)]`, strict AST execution, HTTPS domain quarantine, and verified GitHub source links) + `Sandbox Policy` button.
  - **2x2 Sample Catalog Grid (Zero Fake Ratings/Downloads per R-17/R-38):** Each card displays plugin name, version (`v1.2.0 · Sample Catalog`), **GitHub source repository link** (`github.com/ao3-ensemble/...` in `#F07A7A` `IBM Plex Mono`), plain-language description, explicit permission scope chips (`Active Chapter`, `No Network`, `HTTPS: archiveofourown.org`), and footer (`[Download | v]` split pill, `Downloaded` green badge, or active **M3 Expressive Wavy Linear Progress Bar** `Downloading plugin... 68%` + `Cancel`, paired with `Details & Comments`).
- **`3F · Plugin Detail & Reviews` (`1360x860`):**
  - **Titlebar & Hero:** `<- Back to Marketplace`, `Marketplace / AO3 Dialogue Formatter`, `Sign In` pill, `[Sandbox Active v]` + hero card with `Open on GitHub` outlined button and `[Download | v]` split pill.
  - **Left Column (Capabilities & GitHub Source):** Overview + Declared Sandbox Permissions (`Active Chapter (Read / Write)`, `Network Access: None`) stacked above a dedicated **Source Repository (GitHub)** card (`Source Available` badge, `Repository` URL, verified `Release Tag`, AST-sandboxed `Entrypoint`, `View Source on GitHub`, `Inspect .er Manifest`).
  - **Right Column (Account-Gated Reviews & Comments):** Publicly readable `Community Comments & Reviews` (`Read-only` badge) above a locked review composer (`Account required to review or comment`, explaining that anyone can inspect plugins and read comments while signing in is required to post, reply, or flag issues), disabled composer preview, `Sign in with GitHub` primary CTA, `Create Account` outlined button, and disabled `Post Review` button (`opacity: 0.42`).
- **`3G · Marketplace (Skills)` (`1360x860`):**
  - **Shell & Controls:** Matching `1360x860` Marketplace shell with `[MCP :26303 v]` titlebar pill, `Skills` tab active (`Plugins (.er)` | `Skills`), `Search agent skills...`, `[Import Local SKILL.md | v]` split pill, skill category chips (`All Skills`, `AO3 Formatting`, `Lore & Continuity`, `Work Skin CSS`, `Proofreading`, `MCP Workflows`), and an `Agent Skills for Ensemble MCP` banner (`SKILL.md` instruction bundles with `How Skills Work` CTA).
  - **2x2 Sample Skills Grid:** `AO3 Tag & Warning Auditor`, `Work Skin CSS Helper` (`Downloaded`), `Lore Continuity Checker` (M3 wavy download progress `Downloading skill... 74%` + `Cancel`), and `Beta Reader Pass`, each showing its **GitHub source link**, MCP scope chips (`MCP: Read Chapters`, `MCP: Work Skin CSS`, `MCP: Lore Graph`, `SKILL.md Only`, `No Network`), `[Download | v]`, and `Details & Comments`.

---

## 5. Tauri v2 Migration Blueprint

### 5.1 Workspace Architecture Mapping

The existing repository cleanly isolates UI from domain logic. Six of the seven workspace crates require **zero UI dependencies** and should be linked directly into Tauri's `crates/ensemble-tauri/Cargo.toml` (keeping `tauri` out of the 6 core crates):

| Existing Crate | Role in Tauri v2 Architecture | Required Changes |
|---|---|---|
| `ensemble-core` | Project `.ao3proj` serialization, chapters, snapshots, diffing, lore `.grph` | Expose async-safe `State<Mutex<ProjectSession>>` structs; surface Lore Graph nodes/edges via Tauri commands |
| `ensemble-html` | AO3 tag whitelist, sanitizer, HTML/CSS linters, formatter, spellcheck | Return structured `DiagnosticItem { line, col, severity, message, fix_hint }` JSON for CodeMirror 6 inline markers |
| `ensemble-theme` | `AppTheme`, `SkinFlavor`, `AppSettings`, wallpaper Material You colors | Emit structured `ThemeTokens` JSON over IPC to drive frontend CSS variables directly (resolving the current GTK4 disconnect) |
| `ensemble-plugin-engine` | Sandboxed `.er` interpreter, `ResourceGuard`, domain quarantine | Stream plugin UI descriptors and telemetry via Tauri Channels (`tauri::ipc::Channel`) |
| `ensemble-net` | AO3 scraper, session, work/series fetcher, updater | Run asynchronously on Tauri's Tokio runtime; add AO3 Import modal commands |
| `ensemble-mcp` | Embedded WebSocket MCP server (`ws://127.0.0.1:26303`), 36 tools | Emit `mcp-status-changed` and `agent-audit` events to frontend status bar |
| `ensemble-app` *(Retire)* | GTK4 + Libadwaita + WebKitGTK shell | Replace with workspace crate `crates/ensemble-tauri/` (`lib.rs`, `capabilities/default.json`, `tauri.conf.json` with `frontendDist: "../../dist"`) + Web frontend (`src/`) |

### 5.2 Custom Frameless Windowing Setup (`crates/ensemble-tauri/`)
1. **`tauri.conf.json` Window Config:** Set `"decorations": false`, `"transparent": false` (solid `--color-surface-base` avoids Linux compositor transparency glitches while keeping `border-radius` cleanly masked or OS-framed on tiled WMs), `"minWidth": 900`, `"minHeight": 600`, `"width": 1440`, `"height": 900`.
2. **`capabilities/default.json`:** Explicitly grant only required permissions (`core:default`, `core:window:allow-start-dragging`, `core:window:allow-minimize`, `core:window:allow-toggle-maximize`, `core:window:allow-close`, `core:window:allow-is-maximized`, plus `dialog:default` and `clipboard-manager:default` if used).
3. **Linux Wayland/X11 Ergonomics:** Include 6px invisible edge resize handles in the frontend root shell (or use Tauri's `startResizeDragging(direction)` on pointer down) so frameless resizing works reliably across GNOME Wayland, KDE Plasma, Hyprland, Windows, and macOS. Put window controls on the right on Linux/Windows and optionally mirror macOS traffic-light order (`close, minimize, maximize` on left) when `navigator.platform` / Tauri OS API reports `macos`.

### 5.3 Solving GTK4 / WebKitGTK Pain Points in the Frontend
- **Replace `contenteditable` + `execCommand` + `document.title` sync hack:** Use **ProseMirror / TipTap** configured with an explicit AO3-allowed schema (`p`, `h1`-`h6`, `strong`, `em`, `u`, `s`, `blockquote`, `ul`, `ol`, `li`, `a`, `img`, `hr`, `span.workskin`, `div.workskin`). Every edit produces deterministic, sanitized HTML without WebKitGTK DOM drift.
- **Replace plain `gtk::TextView`:** Use **CodeMirror 6** for `Raw HTML` and `Work Skin CSS` with native syntax highlighting, line numbers, minimap/overview ruler, inline lint squiggles wired to `ensemble-html`, and built-in `Ctrl+F` / `Ctrl+R` Find & Replace.
- **Eliminate `unload_inactive_tabs()` buffer-wiping:** Keep editor state in lightweight JS/Rust document models so switching between `Rich Text`, `Raw HTML`, and `Work Skin CSS` preserves scroll position, undo stack, and cursor selection instantaneously.
- **Eliminate brute-force Reversi `!important` overrides:** Scope preview styling inside `#workskin` using CSS variables and clean cascade layers (`@layer ao3-base, workskin, reversi-override`).
- **Fix Linux-only `/proc` dependency & stale artifacts:** Replace `task_mgr.rs` `/proc/{pid}/status` parsing with the cross-platform `sysinfo` Rust crate, and clean up stale `Slint` / `Wry` / `StandardQt` / `build-win/` / `cmake/` references during migration.

---

## 6. UX Heuristics Audit (Nielsen's 10 + Krug's Trunk Test)

### Usability Heuristic Audit: Legacy GTK4 Shell vs. Redesigned Tauri Editorial Shell

**Context:** Desktop creative writing studio (`ao3-typewriter` v1.3.0 -> Tauri v2 rework) · Audience: AO3 fanfiction authors (novice WYSIWYG writers to power HTML/CSS skin authors) · Primary task: Draft, format, lint, preview, and export AO3-compliant multi-chapter works.

#### Critical (Fixed in Redesign)
- **Silent/Broken Theme Customization Disconnect** *(Heuristic #4: Consistency & Standards, #1: Visibility of System Status)*: `ensemble-theme` exposes `Ao3Reversi`, `Darker`, `MaterialYou`, and `KdeUi`, yet the GTK4 UI ignores them and only flips Libadwaita light/dark. **Fix:** Bind `ThemeManager` outputs directly to CSS custom properties and show live swatches in the Theme Switcher popover.
- **Tab Switching Wipes Buffers & Scroll Position** *(Heuristic #3: User Control & Freedom, #1: Visibility of System Status)*: `unload_inactive_tabs()` in `window.rs` clears `TextView` buffers and blanks the `WebView` with a 20ms spinner on every mode switch, losing cursor and scroll state. **Fix:** Maintain persistent ProseMirror and CodeMirror 6 editor states backed by `ensemble-core`.

#### Major (Fixed in Redesign)
- **Raw Emoji & Symbolic Icon Split** *(Heuristic #2: Match System & Real World, #4: Consistency & Standards)*: Mixing raw emoji (`✍️`, `🏷️`, `🎨`, `🔗`, `⚠️`) with GNOME symbolic icons creates inconsistent visual weight, OS-dependent rendering, and screen-reader clutter. **Fix:** Unify on `Material Symbols Rounded` with accessible names (`aria-label`).
- **Missing Find & Replace (`Ctrl+F` / `Ctrl+R`)** *(Heuristic #7: Flexibility & Efficiency of Use)*: Documented in `README.md` but absent from `window.rs` keybindings and `gtk::TextView`. **Fix:** Expose visible `Find  Ctrl+F` trigger in the mode bar and wire CodeMirror/ProseMirror search panels.
- **Destructive Chapter Deletion Lacks Quick Undo** *(Heuristic #3: User Control & Freedom, #5: Error Prevention)*: Chapter removal relies on confirmation dialogs that users click past blindly. **Fix:** Pair chapter deletion with a timed non-blocking Undo toast (`Deleted Chapter 4` + `Undo`).
- **Unreachable Backend Features** *(Heuristic #6: Recognition Rather Than Recall)*: Lore Graph (`.grph`) and AO3 Import exist in backend crates without UI entry points. **Fix:** Add clean navigation slots in the redesigned sidebar/menu once wired in Tauri.

#### Minor (Fixed in Redesign)
- **Plain `TextView` Without Syntax Highlighting or Inline Lint Jump** *(Heuristic #9: Recognize, Diagnose & Recover from Errors)*: Raw HTML and Work Skin CSS lack syntax coloring and inline squiggles. **Fix:** CodeMirror 6 diagnostics gutter + inline banner with `Jump to line`.
- **Case-Sensitive Linux Icon Bug** *(Heuristic #4: Consistency & Standards)*: `"document-Revert-symbolic"` in `task_mgr.rs:320` fails icon lookup. **Fix:** Eliminated by bundling `Material Symbols Rounded` in the Tauri frontend.

#### Working Well (Preserved from v1.3.0)
- **Real-time Diagnostics Counter (`0 Problems` / `N Warnings`)** in the top bar keeps AO3 compliance continuously visible (Heuristic #1).
- **Side-by-Side AO3 `#workskin` Live Preview with `Default` / `Reversi` Toggle** lets authors inspect final AO3 rendering before pasting (Heuristic #2, #6).
- **Decoupled 6-Crate Rust Core** protects project data integrity, snapshots, and HTML sanitization across the migration.

#### Top 3 Priorities for Tauri Implementation
1. **Wire `ThemeManager` tokens to CSS variables + custom 40px Tauri titlebar** so light/dark/Reversi parity works across every control.
2. **Replace WebKitGTK `contenteditable` and `gtk::TextView` with ProseMirror + CodeMirror 6** to eliminate state loss on tab switches and deliver syntax highlighting + Find/Replace.
3. **Ship `Material Symbols Rounded` + full `:focus-visible` keyboard navigation + R-27 states** across all menus, popovers, sidebars, and dialogs.

#### Krug Quick Diagnostic Score
- **Legacy GTK4 Shell Score: 6 / 10** (loses 2 points for tab-switch state wipe / broken theme wiring, 1 point for missing `Ctrl+F` / inline HTML recovery, 1 point for inconsistent emoji + symbolic icon labeling).
- **Target Tauri Redesign Score: 10 / 10** (all 10 Krug diagnostic rows satisfied: clear hierarchy, single primary CTA per surface, persistent "you are here" chapter marker, visible `Find Ctrl+F`, live save/MCP status, plain error recovery, Undo toast, keyboard-only operability, labeled controls, and zero cognitive friction).

---

## 7. Accessibility Acceptance Criteria & Copy Standards

### 7.1 Testable WCAG 2.2 AA Acceptance Criteria
1. **Contrast:** Every normal text/background pair achieves `>= 4.5:1`, every large text (`>= 18px`) and UI control boundary/focus ring achieves `>= 3.0:1` across all shipped themes (verified via `contrast-check.py`).
2. **Keyboard-Only Navigation:** `Tab` / `Shift+Tab` traverses titlebar actions, chapter sidebar, mode tabs, formatting toolbar, editor canvas, preview toggle, and status bar in visual order. Arrow keys navigate menus, radio popovers, and segmented tabs. `Escape` closes every dropdown, popover, and modal and restores focus to the invoking trigger.
3. **Focus Visibility:** `:focus-visible` renders a `2px` solid `--color-focus-ring` (`#F07A7A` dark / `#990000` light) with `2px` offset; `outline: none` without a custom focus ring is strictly prohibited.
4. **Accessible Names & Semantics:** Native `<button type="button">`, `<a href>`, `<label for>`, and ARIA roles (`tablist`, `tab`, `menu`, `menuitem`, `radiogroup`, `dialog`) are used consistently. Icon-only buttons carry `aria-label` matching their tooltip; decorative or paired icons carry `aria-hidden="true"`.
5. **Reduced Motion & Zoom:** All UI transitions stop or simplify under `@media (prefers-reduced-motion: reduce)`. Interface remains usable without horizontal clipping at `200%` text zoom and `900x600` minimum window size.

### 7.2 Content & Copywriting Standards

| Context | Avoid (Don't) | Use Instead (Do) |
|---|---|---|
| Primary CTA | `"Submit"`, `"Get Started"`, `"Manage"` | `"Create Chapter 1"`, `"Copy AO3 HTML"`, `"Retry Save"` |
| Empty Snapshot State | `"No data available"` | `"No snapshots yet. Save a snapshot before major edits."` |
| Error Recovery | `"Error 0x80: Write failed"` / `"Invalid input"` | `"Could not save project. Check folder permissions and retry."` / `"Use an https:// URL supported by AO3 embeds."` |
| Diagnostics | `"Validation error in DOM"` | `"2 AO3 HTML warnings: unclosed <span> at line 42"` + `"Jump to line 42"` |
| Punctuation & Tone | Em dashes, `"AI Powered"`, `"Seamless"` | Commas, colons, parentheses, and direct plain verbs |

---

## 8. Anti-Patterns & Anti-Slop Delivery Gate

### 8.1 Prohibited Patterns
- **No GTK/Libadwaita Default Chrome:** Never fall back to native OS decorations or unstyled system menus when `decorations: false` is configured.
- **No Raw Emoji in UI Chrome:** Never use Unicode emoji characters inside tabs, toolbar buttons, or status badges.
- **No Unchecked Grey-on-Grey or Raw `#990000` on Dark Text:** Never place `#990000` directly as small text on `#141213` (fails 4.5:1); always use `#F07A7A` (`--color-accent-text`) on dark backgrounds.
- **No Pill-Everything Uniform Radii:** Reserve `9999px` for primary CTAs and compact status pills; keep inputs (`10px`) and toolbar buttons (`6px`) visually distinct.
- **No Endless Animations:** Never add pulsing status dots or looping glows to the MCP indicator or dirty badge (`MOTION 1`).

### 8.2 Anti-Slop Delivery Gate Report (Mode: `during` · Global Preference)

#### Block 1: Hard Gate (Absolute)
- **R-02 PASS:** Zero em dashes (`—`) in Figma frames (`7:87`, `7:321`, `10:2`, `11:2`, `12:2`, `12:162`, `14:2`, `16:2`, `17:2`) and in `UI-PLAN.md`.
- **R-03 PASS:** Desktop target minimum (`900x600`) and narrow-pane toolbar overflow behavior (`more_horiz` popover, collapsible sidebar) specified with zero horizontal overflow; verified `1440x900` dark/light mockups have zero clipped text.
- **R-17 / R-18 / R-36 / R-38 PASS:** Zero fabricated statistics, testimonials, or fictional people. Sample project uses clearly labeled sample draft fiction (`Harbor Rain.ao3proj`, `Sample Draft · Pier 4 Boathouse`).
- **R-23 PASS:** App monogram `[E]` explicitly documented as a geometric placeholder pending user confirmation of `resources/icon.png` color adaptation.
- **R-24 / R-26 PASS:** Every control shown in Figma and `UI-PLAN.md` maps to a real `ensemble-core`/`ensemble-html`/`ensemble-theme`/`ensemble-mcp` capability or Tauri window command.
- **R-25 PASS:** All dark and light text/surface/accent/border/status pairs verified via `contrast-check.py` (text `>= 5.50:1` to `16.31:1`; non-text outline/focus `>= 3.47:1` to `8.36:1`).
- **R-27 PASS:** Empty (`Chapters (Empty)`, `Empty State` snapshots), Loading (`Loading Chapter 3...`), and Error (`Could not save project...` + `Retry Save`) states explicitly designed on Page `02 · Windowing & Components`.
- **R-28 PASS:** No generic FAQ section created.
- **R-32 / R-39 PASS:** `:focus-visible` rings (`2px` `#F07A7A` / `#990000`), full keyboard navigation map, `cursor: pointer`/`not-allowed`, native semantic roles, and `aria-label` specs documented and mocked across buttons, inputs, select fields, menu rows, tabs, and sidebar items.
- **R-33 PASS:** No external patch scripts used; tokens and specs written cleanly at source.
- **R-34 PASS:** Full theme parity demonstrated side-by-side in both `AO3 Reversi Dark` and `Paper Light` across Foundations (`7:87`), Windowing (`10:2`), Components (`11:2`), and full Editor Shell mockups (`12:2`, `12:162`).
- **R-35 PASS:** Deliverable is a Figma/FigCraft design system + markdown specification (not an executable build); verified every created Figma artboard visually via captured PNG screenshots (`steps/86/media_0.png`, `steps/96/media_0.png`, `steps/106/media_0.png`, `steps/112/media_0.png`, `steps/118/media_0.png`, `steps/118/media_1.png`, `steps/145/media_0.png`, `steps/151/media_0.png`, `steps/157/media_0.png`) and verified contrast via Python script. Artboards `3E`, `3F`, and `3G` (separated download-only Marketplace for Plugins & Skills with GitHub source links and account-gated reviews) were subsequently built and visually verified in FigCraft (`0.20.0`).
- **R-37 PASS:** Explicit Editorial Material 3 direction aligned with user via `/grill-me` before Figma construction.
- **R-40 PASS:** Static design/spec task; no web metrics fabricated or unmeasured numbers claimed.

#### Block 2: Purpose-Gate (Technique + Written Reason)
- **R-01 / R-04 / R-06 / R-07 / R-09 / R-10 / R-12 / R-13 / R-14 / R-19 / R-22 PASS:** Zero decorative gradients, zero AI sparkle/orb icons, zero background grids, zero glassmorphism stacks, zero glowing/pulsing status dots, zero generic illustrations. Elevation shadows (`elevation-2`) restricted solely to floating popovers, menus, and window shells; `Material Symbols Rounded` chosen specifically to replace mixed GTK symbolic/emoji chrome; typography chosen by functional role (`Plus Jakarta Sans` / `Literata` / `IBM Plex Mono`).

#### Block 3: Liveliness
- **Dials Declared:** `ENERGY 2 / RHYTHM 2 / MOTION 2`, Design Read declared at top.
- **Focal Point & Accent:** Manuscript canvas + single primary crimson CTA (`#990000` / `#F07A7A` tonal active state) with generous whitespace and clear hierarchy; M3 morphing and wavy progress indicators animate strictly during active operations and respect `prefers-reduced-motion: reduce`.

#### Block 4: Craftsmanship & Quality Locks
- **C-1 to C-5, R-05, R-11, R-15, R-16, R-20, R-21, R-29, R-30, R-31 PASS:** Custom domain-tailored workspace shell (not a generic SaaS dashboard template), active palette locked to 1 brand crimson + warm neutrals + semantic status, deliberate radius scale, specific action CTAs, zero buzzwords, and every decision justified in Section 1.

---

## 9. Figma Review Guide & Engineering QA Checklist

### 9.1 Figma File & Node Map (`Fn5UBMDQMgp6udP5XWZzvP`)
Evaluate and rate the reworked elements across the 3 consolidated pages in Figma:

1. **Page `01 · Foundations & Iconography` (`0:1`)**
   - `1A · Foundations & Tokens` (`7:87`): `AO3 Reversi Dark` & `Paper Light` color tokens with AA ratios, 3-font typography scale, spacing & radius hierarchy.
   - `1B · Iconography (Rounded)` (`7:321`): Legacy emoji replacement strip + 4 groups of `Material Symbols Rounded` glyphs (`20px`).
2. **Page `02 · Windowing & Components` (`7:2`)**
   - `2A · Windowing & Navigation` (`10:2`): Custom 40px frameless Tauri titlebar (4 states), Segmented Editor Tabs (Dark/Light/Focus), Bottom Status Bar (Online/Offline/Light), Chapter Sidebar (Default/Hover/Active/Focus/Empty).
   - `2B · Dropdowns, Controls & Feedback` (`11:2`): App Menu Dropdown (Dark/Light), Theme Switcher Popover, Work Skin Class Picker Popover, Rating Select states, Material 3 Button Matrix (Dark/Light), Rich Text Formatting Toolbar (Dark/Light), Text Inputs, Inline Diagnostics Banner, Undo Toast, and R-27 Empty/Loading/Error cards.
   - `2C · Split Menus, Collapsible & M3 Loading` (`14:2`): Google Workspace-style split pill buttons and rich contextual popovers (Dark/Light), collapsed `56px` icon rail + hover shortcut tooltip, expanded collapsible accordion sidebar, M3 Expressive 6-shape morphing loading indicators (`48dp`/`38dp`), and wavy/flat linear + circular progress indicators with `4dp` stop dots.
3. **Page `03 · App Screens & Mockups` (`7:3`)**
   - `3A · Editor Shell (AO3 Reversi Dark)` (`12:2`, `1440x900`): Full assembled dark studio workspace.
   - `3B · Editor Shell (Paper Light)` (`12:162`, `1440x900`): Full assembled light paper workspace.
   - `3C · Main Menu (Welcome)` (`16:2`, `1440x900`): Centered 2-column welcome shell with sample recent projects, editorial tip card, MCP titlebar pill, and primary/secondary workspace launchers.
   - `3D · Settings & Preferences` (`17:2`, `1280x840`): Collapsible category rail, 4 visual theme cards, typography/editor switches, and MCP endpoint + reset split pill.
   - `3E · Marketplace (Plugins)` *(Built & verified in FigCraft)*: Download-only `.er` plugin catalog separated from `Manage Installed`, with GitHub source links and M3 wavy download progress (Section `4.7.3`).
   - `3F · Plugin Detail & Reviews` *(Built & verified in FigCraft)*: Plugin overview, sandbox scopes, GitHub source repository card, public read-only comments, and account-gated review composer (Section `4.7.3`).
   - `3G · Marketplace (Skills)` *(Built & verified in FigCraft)*: Download-only `SKILL.md` catalog for Ensemble MCP with GitHub source links and MCP scopes (Section `4.7.3`).
- **Local Variable Collections:** Figma (`Primitives` `VariableCollectionId:7:4`, `Color` `VariableCollectionId:7:37`, `Spacing` `VariableCollectionId:7:74`, `Radius` `VariableCollectionId:7:81`); FigCraft (`Color` with `Reversi Dark` / `Paper Light` modes, `Spacing`, `Radius`).

### 9.2 Engineering QA Checklist (Before Merging Tauri PRs)
- [ ] `crates/ensemble-tauri/tauri.conf.json` sets `"decorations": false` and `"frontendDist": "../../dist"`, and `crates/ensemble-tauri/capabilities/default.json` grants explicit window drag/minimize/maximize/close permissions.
- [ ] Window drag region excludes all clickable buttons and supports double-click maximize + 6px edge resize on Linux Wayland/X11.
- [ ] `ThemeManager` colors and `AppTheme` selection bind directly to CSS custom properties with zero hardcoded dark/light theme disconnects.
- [ ] Both `reversi` and `paper-light` themes pass `contrast-check.py` for every text, icon, border, and `:focus-visible` ring.
- [ ] `Rich Text` uses ProseMirror/TipTap with an AO3-safe schema and preserves state across `Rich Text` / `Raw HTML` / `Work Skin CSS` tab switches.
- [ ] `Raw HTML` and `Work Skin CSS` use CodeMirror 6 with syntax highlighting, `ensemble-html` inline diagnostics, and working `Ctrl+F` / `Ctrl+R`.
- [ ] All icons use `Material Symbols Rounded` (zero raw Unicode emoji in chrome/tabs/toolbars) with `aria-label` on icon-only buttons.
- [ ] Every async view (Chapters, Snapshots, Diagnostics, Plugins) implements explicit Empty, Loading, and Error states, and chapter deletion includes a working Undo toast.
- [ ] Chapter sidebar rows span 100% width at rest with zero reserved dead space; hover/`:focus-within` actions render as a right-anchored fade overlay (`more_horiz` menu, max 2 controls) without shifting or prematurely truncating titles.
- [ ] `task_mgr` uses cross-platform `sysinfo` instead of Linux-only `/proc` reads.
