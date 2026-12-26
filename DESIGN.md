---
version: 0.3.0
name: Dust Slant
description: "Vela Browser v0.3.0 default design system: Dust Slant (obsidian void canvas, blazing orange poster sheet, hot-magenta peak accents, bone-white display capitals, slanted parallelogram controls) as the primary theme across all 7 app shells and website, with optional Sheer Achromatic Glass (glass-dark / glass-light + Windows 11 DWM Mica, Mica Alt, Acrylic, Solid), Night Sky, Warm Paper, and Custom Theme Builder."
single_source_of_truth:
  app: crates/vela-app/wwwroot/styles/tokens.css
  site: docs/styles/tokens.css
default_theme: dust-slant
default_material: mica
---

# Vela Browser Design System (`v0.3.0`)

`DESIGN.md` defines **Dust Slant** as the default primary theme across all 7 desktop shells (`sidebar`, `topbar`, `overlay`, `notes`, `peek`, `mini`, `commandbar`) and the website (`docs/`). All color, radius, elevation, spacing, and typography tokens live exclusively in `crates/vela-app/wwwroot/styles/tokens.css` and `docs/styles/tokens.css` (zero raw hex outside `tokens.css`).

## 1. Primary Default Theme: Dust Slant (`data-theme="dust-slant"`)

### Core Palette
| Token | Value | Role |
| :--- | :--- | :--- |
| `--surface-base` / `--surface-sidebar` | `#0a0a0a` | Void obsidian canvas and pinned sidebar |
| `--surface-elevated` / `--surface-card` | `#171614` | Quiet dark panels and data cards |
| `--surface-recessed` | `#1f1e1c` | Recessed inputs and badges |
| `--poster-bg` | `#cc3700` | Poster sheet hero surface |
| `--poster-silhouette` / `--accent-peak` | `#ff2e93` | Hot-magenta peak accent and silhouettes |
| `--action-primary` | `#ff4b0a` | Primary CTA, active chips, active left bar |
| `--text-primary` / `--poster-bone` | `#f6f1e7` | Bone-white primary ink |
| `--text-muted` | `#9e9b94` | Muted metadata and tabular labels |

### Component Grammar
- **Parallelogram slant accents:** `.slant-chip`, `.note-chip`, `.slant-btn-primary`, `.slant-btn-secondary`, and `.ram-trim-btn` use clipped `::before` layers so focus rings never clip.
- **Unified radius ladder:** `--radius-xs: 4px`, `--radius-sm: 6px`, `--radius-md: 12px`, `--radius-card: 22px`, `--radius-hero-card: 26px`, `--radius-poster-bottom: 38px`, `--radius-pill: 999px`.
- **Consistent selection marker:** `3px` `--action-primary` left accent bar on `.tab-row.active`, `.omni-item.selected`, and `.cmd-item.selected`.
- **Typography:** Compressed italic uppercase display headings (`--font-display`), upright sans UI (`--font-ui`), tabular monospace readouts (`--font-mono`).

## 2. Optional Switchable Themes & Native Win11 DWM Materials

### Built-in Themes
| Theme ID | Label | Role | Color Scheme |
| :--- | :--- | :--- | :--- |
| `dust-slant` | Dust Slant | **Default primary theme** | Dark |
| `glass-dark` | Sheer Glass Dark | Optional achromatic dark glass (Win11 DWM) | Dark |
| `glass-light` | Sheer Glass Light | Optional daylight frosted glass (Win11 DWM) | Light |
| `night-sky` | Night Sky | Optional dark cardstock theme | Dark |
| `warm-paper` | Warm Paper | Optional daylight cardstock theme | Light |
| `custom-*` | Custom Theme Builder | User-defined SQLite themes | Configurable |

Legacy `dark` and `light` IDs map to `glass-dark` and `glass-light`.

### Native Window Materials (for `glass-dark` / `glass-light`)
On Windows 11 (`build >= 22621`), Vela applies native DWM materials through `DwmExtendFrameIntoClientArea` and `DWMWA_SYSTEMBACKDROP_TYPE` (restored on `WindowEvent::Focused(true)`):
- `mica`: `DWMSBT_MAINWINDOW` (default when a Glass theme is selected)
- `mica-alt`: `DWMSBT_TABBEDWINDOW`
- `acrylic`: `DWMSBT_TRANSIENTWINDOW` (subtle noise grain `--acrylic-grain-opacity: 0.024`)
- `solid`: `DWMSBT_NONE` (opaque matte, zero backdrop blur)

Dust Slant, Night Sky, Warm Paper, and older Windows/macOS/Linux builds (`supports_native_glass = false`) use opaque/solid surfaces automatically.

### Strict 5-Layer Blur Dose Cap (Glass Modes Only)
`backdrop-filter: blur(22px) saturate(140%)` applies strictly to `.glass-menu`, `.ctx-menu`, `.omni-dropdown`, `.cmd-shell`, and `.toast-bar` (cleared to `none` in `solid` mode). Cards, tiles, and the sidebar rail never apply backdrop blur.

## 3. Shell Architecture & Interaction Rules
- **Pre-paint zero-flash hydration:** `make_protocol_handler(appearance)` injects `data-theme`, `data-material`, and `data-native-glass` into served HTML before first paint. Transitions stay gated behind `data-motion-ready="true"` after initial layout ticks.
- **Custom accessible dropdowns (`glass-select.js`):** Zero native `<select>` elements across the app UI. Uses `role="combobox"` / `role="listbox"` with Arrow/Enter/Escape navigation and viewport-safe flip/clamp positioning.
- **Anchored omnibox popup:** Sized strictly to result count inside the Vela window bounds (`set_window_owner`, zero double corners), strips `http`/`www.` prefixes on normal queries, filters `/sorry/index` history noise, ranks direct URL/search row first (`960`), and submits on `mousedown` to beat blur-close races.
- **Topbar overflow safety:** `overflow: hidden` on `.topbar-root`, flexible `.tb-url-form` (`flex: 1 1 160px; min-width: 90px`), and `.tb-chip` label collapse at `<= 1080px`.
- **Accessibility:** WCAG 2.2 AA text and non-text contrast across all 5 built-in themes and 8 glass modes, visible focus rings, `prefers-reduced-motion: reduce`, and `>= 44px` touch targets at `402x874` mobile reflow.
