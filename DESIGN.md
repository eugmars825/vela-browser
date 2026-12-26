---
version: 0.3.0
name: Sheer Achromatic Glass
description: "Vela Browser v0.3.0 design system: calm, upright achromatic glass chrome layered over native Windows 11 DWM Mica, Mica Alt, or Acrylic backdrops (opaque solid fallback on older Windows, macOS, and Linux), paired with translucent blue-glass primary actions and frosted neutral secondary surfaces. Preserves Dust Slant, Night Sky, Warm Paper, and Custom Theme Builder as switchable themes."
single_source_of_truth:
  app: crates/vela-app/wwwroot/styles/tokens.css
  site: docs/styles/tokens.css
default_theme: glass-dark
default_material: mica
---

# Vela Browser Design System (`v0.3.0`)

`DESIGN.md` documents the active **Sheer Achromatic Glass** design system introduced in `v0.3.0`. All color, radius, elevation, spacing, and typography values live exclusively in `crates/vela-app/wwwroot/styles/tokens.css` and `docs/styles/tokens.css` (zero raw hex outside `tokens.css`).

The previous `Dust Slant` alpha card is retained as a switchable theme (`data-theme="dust-slant"`), alongside `night-sky`, `warm-paper`, and SQLite-backed user themes.

## 1. Themes & Native Surface Materials

### Built-in Themes
| Theme ID | Label | Role | Color Scheme |
| :--- | :--- | :--- | :--- |
| `glass-dark` | Glass Dark | Default primary theme (`v0.3.0`) | Dark |
| `glass-light` | Glass Light | Companion daylight glass theme | Light |
| `dust-slant` | Dust Slant | Preserved poster-first slanted theme | Dark |
| `night-sky` | Night Sky | Preserved dark cardstock theme | Dark |
| `warm-paper` | Warm Paper | Preserved daylight cardstock theme | Light |
| `custom-*` | Custom Theme Builder | User-defined SQLite themes | Configurable |

Legacy `dark` and `light` theme IDs map to `glass-dark` and `glass-light`.

### Native Window Materials (8 Glass Modes: `glass-dark` / `glass-light` x 4 materials)
On Windows 11 (`build >= 22621`), Vela applies native DWM materials through `DwmExtendFrameIntoClientArea` and `DWMWA_SYSTEMBACKDROP_TYPE`, restoring them on `WindowEvent::Focused(true)`:
- `mica`: `DWMSBT_MAINWINDOW` (default calm frosted base)
- `mica-alt`: `DWMSBT_TABBEDWINDOW` (slightly deeper tint for tabbed shells)
- `acrylic`: `DWMSBT_TRANSIENTWINDOW` (translucent with subtle noise grain `--acrylic-grain-opacity: 0.024`)
- `solid`: `DWMSBT_NONE` (opaque matte surfaces, zero backdrop blur)

On older Windows, macOS, and Linux (`supports_native_glass = false`), glass themes fall back cleanly to opaque/solid surfaces.

## 2. Core Tokens Summary

### Typography
- UI: `"Segoe UI Variable", "Segoe UI", system-ui, -apple-system, sans-serif` (upright; no forced italic slant in Sheer Glass)
- Mono / Tabular figures: `"Cascadia Code", "Consolas", ui-monospace, monospace` with `font-variant-numeric: tabular-nums`
- Display (legacy Dust Slant): `"Segoe UI Variable Display", "Bahnschrift", "SF Pro Compressed", "Arial Narrow", system-ui, sans-serif`

### 6-Tier Radius Scale (Glass Themes)
| Token | Value | Typical Use |
| :--- | :--- | :--- |
| `--radius-xs` | `6px` | Favicons, inline action chips, micro badges |
| `--radius-sm` | `8px` | Compact buttons, toolbar chips, segmented items |
| `--radius-md` | `12px` | URL pill, cards, inputs, popovers |
| `--radius-lg` | `16px` | Hero frames, sheets, modal containers |
| `--radius-xl` | `18px` | Command bar shell |
| `--radius-pill` | `999px` | Switches, circular controls, status dots |

### Color Roles (Representative Glass Values)
| Role | `glass-dark` (Mica) | `glass-light` (Mica) |
| :--- | :--- | :--- |
| `--text-primary` | `#f4f4f6` | `#111216` |
| `--text-secondary` | `#d2d2dc` | `#3c404a` |
| `--text-muted` | `#c2c2ce` | `#4c515c` |
| `--surface-recessed` | `rgba(0, 0, 0, 0.18)` | `rgba(255, 255, 255, 0.28)` |
| `--surface-base` | `rgba(14, 14, 16, 0.14)` | `rgba(255, 255, 255, 0.22)` |
| `--surface-elevated` | `rgba(255, 255, 255, 0.065)` | `rgba(255, 255, 255, 0.62)` |
| `--surface-card` | `rgba(255, 255, 255, 0.045)` | `rgba(255, 255, 255, 0.54)` |
| `--surface-popover` | `rgba(20, 20, 24, 0.84)` | `rgba(252, 252, 254, 0.88)` |
| `--border-subtle` | `rgba(255, 255, 255, 0.09)` | `rgba(17, 18, 22, 0.09)` |
| `--border-strong` | `rgba(255, 255, 255, 0.18)` | `rgba(17, 18, 22, 0.18)` |
| `--border-control` | `rgba(255, 255, 255, 0.46)` | `rgba(17, 18, 22, 0.54)` |
| `--action-primary` | `#2563eb` | `#2563eb` |
| `--action-primary-text` | `#93c5fd` | `#183aa2` |
| `--action-focus-ring` | `#60a5fa` | `#1d4ed8` |
| `--action-glass-bg` | `rgba(59, 130, 246, 0.34)` | `rgba(37, 99, 235, 0.20)` |
| `--action-glass-fg` | `#ffffff` | `#122b73` |
| `--status-success` | `#6ee7b7` | `#065f46` |
| `--status-warning` | `#fcd34d` | `#92400e` |
| `--status-error` | `#fca5a5` | `#991b1b` |

Check `tokens.css` directly for full `mica-alt`, `acrylic`, `solid`, engine tint, folder color, and legacy theme token definitions.

## 3. Strict Blur Dose Cap (5 Layers Max)

`backdrop-filter: blur(22px) saturate(140%)` is restricted to transient overlay chrome only:
1. `.glass-menu` (custom dropdown popovers)
2. `.ctx-menu` (context menus)
3. `.omni-dropdown` (inline omnibox menus)
4. `.cmd-shell` (floating command bar / anchored omnibox window)
5. `.toast-bar` (transient toast banners)

In `solid` material mode, `backdrop-filter` is cleared to `none`. Cards, tiles, settings rows, and the sidebar rail never apply CSS backdrop blur. On the website (`docs/`), blur is restricted to header, mobile drawer, and lightbox modal.

## 4. Shell Architecture & Interaction Rules
- **Pre-paint zero-flash hydration:** `make_protocol_handler(appearance)` injects `data-theme`, `data-material`, and `data-native-glass` into served HTML before first paint. CSS transitions stay gated behind `data-motion-ready="true"` after initial layout ticks.
- **Custom accessible dropdowns (`glass-select.js`):** Zero native `<select>` elements across the app UI. Uses `role="combobox"` / `role="listbox"` with Arrow/Enter/Escape navigation, viewport-safe flip/clamp positioning, and `<label for>` click-bounce guarding.
- **Anchored omnibox popup:** Sizes strictly to result count inside the Vela window bounds with `set_window_owner`, no double border-radius corners, direct URL/search row ranked first (`960`), `www.`/`http` stripping on normal queries, and `mousedown` submission to avoid blur-close races.
- **Topbar safety:** `overflow: hidden` on `.topbar-root`, flexible `.tb-url-form` (`flex: 1 1 160px; min-width: 90px`), and `.tb-chip` label collapse at `<= 1080px` to prevent clipping on narrower or DPI-scaled displays.
- **Accessibility:** WCAG 2.2 AA text and non-text contrast across all 5 built-in themes and 8 glass modes, visible focus rings, `prefers-reduced-motion: reduce` support, and `>= 44px` touch targets at `402x874` mobile reflow.
