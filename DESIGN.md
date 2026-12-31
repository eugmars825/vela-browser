---
version: 0.3.6
name: Dust Slant
description: "Vela Browser v0.3.6 default design system: Dust Slant (obsidian void canvas, blazing orange poster sheet, hot-magenta peak accents, bone-white display capitals, unified slanted parallelogram controls) as the primary theme across all 7 app shells and website, with optional Sheer Glass (glass-dark / glass-light + Windows 11 DWM & native macOS NSVisualEffectView 4-material glass), macOS-only Night Sky glass, Warm Paper, and Custom Theme Builder."
single_source_of_truth:
  app: crates/vela-app/wwwroot/styles/tokens.css
  site: docs/styles/tokens.css
default_theme: dust-slant
default_material: mica
---

# Vela Browser Design System (`v0.3.6`)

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
- **Unified slanted parallelogram grammar (all 5 themes):** `.slant-chip`, `.note-chip`, `.slant-btn-primary`, `.slant-btn-secondary`, and `.ram-trim-btn` keep clipped `::before` `polygon()` shapes and identical box dimensions (`44x24` toggles, `16x16` checkboxes, uniform `.btn-primary`) across all 5 themes so focus rings never clip and theme switches never shake. Active Sheer Glass controls render vibrant `#ff4b0a` (`--action-primary`) with `#0a0a0a` (`--action-primary-text`) ink (`5.90:1`).
- **Unified radius ladder:** `--radius-xs: 4px`, `--radius-sm: 6px`, `--radius-md: 12px`, `--radius-card: 22px`, `--radius-hero-card: 26px`, `--radius-poster-bottom: 38px`, `--radius-pill: 999px`.
- **Consistent selection marker:** `3px` `--action-primary` left accent bar on `.tab-row.active`, `.omni-item.selected`, and `.cmd-item.selected`.
- **Typography:** Compressed italic uppercase display headings (`--font-display`), upright sans UI (`--font-ui`), tabular monospace readouts (`--font-mono`).

## 2. Optional Switchable Themes & Native Glass Materials (Win11 DWM & macOS `NSVisualEffectView`)

### Built-in Themes
| Theme ID | Label | Role | Color Scheme |
| :--- | :--- | :--- | :--- |
| `dust-slant` | Dust Slant | **Default primary theme** | Dark |
| `glass-dark` | Sheer Glass Dark | Optional dark glass (Win11 DWM & macOS `NSVisualEffectView`) | Dark |
| `glass-light` | Sheer Glass Light | Optional daylight frosted glass (Win11 DWM & macOS `NSVisualEffectView`) | Light |
| `night-sky` | Night Sky | Optional dark theme (cardstock on Win/Linux; native glass on macOS) | Dark |
| `warm-paper` | Warm Paper | Optional daylight cardstock theme | Light |
| `custom-*` | Custom Theme Builder | User-defined SQLite themes | Configurable |

Legacy `dark` and `light` IDs map to `glass-dark` and `glass-light`.

### Native Window Materials (for `glass-dark` / `glass-light`, plus `night-sky` on macOS)
On **Windows 11 (`build >= 22621`)**, Vela applies native DWM materials through `DwmExtendFrameIntoClientArea` and `DWMWA_SYSTEMBACKDROP_TYPE` (restored on `WindowEvent::Focused(true)`):
- `mica` (**Mica**): `DWMSBT_MAINWINDOW` (default when a Glass theme is selected)
- `mica-alt` (**Mica Alt**): `DWMSBT_TABBEDWINDOW`
- `acrylic` (**Acrylic**): `DWMSBT_TRANSIENTWINDOW` (subtle noise grain `--acrylic-grain-opacity: 0.024`)
- `solid` (**Solid**): `DWMSBT_NONE` (opaque matte, zero backdrop blur)

On **macOS**, Vela mounts a behind-window `NSVisualEffectView` (`supports_native_glass = true`) across `glass-dark`, `glass-light`, and macOS-only `night-sky` with 4 native `NSVisualEffectMaterial` options (zero `"Mica"`/`"Win11 DWM"` copy on macOS) and strengthened `Frosted` tint scrims for readability over bright desktop backgrounds:
- `mica` (**Under Window**): `NSVisualEffectMaterialUnderWindowBackground` (`21`, default)
- `mica-alt` (**Sidebar**): `NSVisualEffectMaterialSidebar` (`7`)
- `acrylic` (**Frosted**): `NSVisualEffectMaterialHUDWindow` (`13`, dark) / `NSVisualEffectMaterialPopover` (`6`, light)
- `solid` (**Solid**): hidden (`setOpaque:true`, opaque matte)

Dust Slant, Warm Paper, Windows/Linux Night Sky, and older Windows/Linux builds (`supports_native_glass = false`) use opaque/solid surfaces automatically.

### Strict 5-Layer Blur Dose Cap (Glass Modes Only)
`backdrop-filter: blur(22px) saturate(140%)` applies strictly to `.glass-menu`, `.ctx-menu`, `.omni-dropdown`, `.cmd-shell`, and `.toast-bar` (cleared to `none` in `solid` mode). Cards, tiles, and the sidebar rail never apply backdrop blur.

## 3. Shell Architecture & Interaction Rules
- **Pre-paint zero-flash hydration & zero-shake motion:** `make_protocol_handler(appearance)` injects `data-theme`, `data-material`, and `data-native-glass` into served HTML before first paint. Transitions stay gated behind `data-motion-ready="true"` after initial layout ticks; theme changes trigger a `420ms` paint-only crossfade (`data-theme-switching="true"`, zero layout/transform transitions), and button presses fire `60fps` click-wave feedback (`.vela-click-wave`, `280ms`).
- **Custom accessible dropdowns (`glass-select.js`):** Zero native `<select>` elements across the app UI. Uses `role="combobox"` / `role="listbox"` with Arrow/Enter/Escape navigation and viewport-safe flip/clamp positioning.
- **Anchored omnibox popup:** Sized strictly to result count inside the Vela window bounds (`set_window_owner`, zero double corners), strips `http`/`www.` prefixes on normal queries, filters `/sorry/index` history noise, ranks direct URL/search row first (`960`), and submits on `mousedown` to beat blur-close races.
- **Topbar overflow safety:** `overflow: hidden` on `.topbar-root`, flexible `.tb-url-form` (`flex: 1 1 160px; min-width: 90px`), and `.tb-chip` label collapse at `<= 1080px`.
- **Accessibility:** WCAG 2.2 AA text and non-text contrast across all 5 built-in themes and 8 glass modes, visible focus rings, `prefers-reduced-motion: reduce`, and `>= 44px` touch targets at `402x874` mobile reflow.
