# Vela Browser Screenshots

Verified screenshots of **Vela Browser v0.2.0** (`dist/VelaBrowser/vela-browser.exe`, `3.48 MB` Rust binary) built with the unified **Dust Slant** 7-shell theme (`DESIGN.md`, centralized in `crates/vela-app/wwwroot/styles/tokens.css` across all 7 app shells and the website), switchable themes (**Dust Slant**, **Night Sky**, **Warm Paper**, Custom Theme Builder), dual-core switching, and Wave T-015/T-016 refinements.

## Current T-012 Gallery

### 1. Dust Slant Welcome Poster (`1280x820`)
First-start poster sheet with speed streaks, magenta runner silhouettes, `Start` disc, browser core selector, and live RAM column breakdown.

![Dust Slant Welcome Desktop](./screenshots/01_dust_slant_welcome.png)

### 2. Home with Split View, Link-to-Right, Focus Curtain, Zoom Pill & RAM HUD (`1280x820`)
Topbar displaying `120%` Zoom reset pill, `Parity`, `Capture`, active `Split`, active `Links` (Link-to-Right), `Swap`, `Sync`, `50%` ratio pill, `Focus Curtain` icon, and `Notes`, paired with Home Split Search (`Split` + `Go`) and inline audio mute on the playing tab.

![Home Split View and Zoom Pill](./screenshots/02_home_split_zoom.png)

### 3. Warm Paper Theme Home (`1280x820`)
Warm linen/stone sidebar, crisp `Personal` badge, cobalt RAM bar, and symmetric `Continue & Recent` / `Bookmarks` cards.

![Warm Paper Home](./screenshots/03_warm_paper_home.png)

### 4. Night Sky Theme Home (`1280x820`)
Dark slate cards, harmonious periwinkle accents and RAM bar, zero stark white glare, and clear `+ New Tab` controls.

![Night Sky Home](./screenshots/04_night_sky_home.png)

### 5. Site Boost Studio, Privacy & RAM X-Ray ("Site Receipt") & Permissions (`1280x820`)
Per-host Font Override, Page Tint, and Custom CSS (`#vela-boost`) live on both cores, paired with blocked tracker domain pills, Memory Policy chips (`Default`, `Never Sleep`, `Sleep Fast (30s)`), 1-click `Clear Site Data`, and all 5 Site Permissions rows.

![Site Boost Studio and Privacy X-Ray](./screenshots/05_site_boost_studio.png)

### 6. All Tabs, Workspace Snapshots & Shareable `.vela-pack` (`1280x820`)
Save and restore Space tab sets at `0 MB` standby, export/import zero-secret `.vela-pack` Workspace Packs, and search across Space grids with `0 MB` standby badges.

![All Tabs and Workspace Snapshots](./screenshots/06_workspace_snapshots.png)

### 7. 220px Sidebar URL Mode & Encrypted Notes (`1280x820`)
Scheme-stripped URL bar with ellipsis truncation, 6-column nav strip, single-line container badge, flush-right `0 MB` pill, hidden chip strip on 1 note, legible completed checklist items, and centered `32x32` square Notes Delete button.

![220px Sidebar URL Mode and Notes](./screenshots/07_sidebar_220_notes.png)

### 8. Extensions Manager (`1280x820`)
Baseline-aligned curated `Install Chrome` / `Install Firefox` store cards above demoted local unpacked folder and `.xpi` loaders and custom JS/CSS userscripts.

![Extensions Manager](./screenshots/08_extensions_manager.png)

### 9. Dual-Core Parity Inspector (`1280x820`)
Side-by-side Chrome Core vs Firefox Core metrics (`Title`, `Viewport`, `Scroll Height`, `DOM Nodes`, `Images`, `Console Errors`) with `Save Report to Note`.

![Dual-Core Parity Inspector](./screenshots/09_dual_core_parity.png)

### 10. Mobile Responsive Home (`402x874`)
Single-row scrollable nav bar with right-edge fade, `>=44px` tap targets, icon-only `Split` search button, and zero horizontal overflow.

![Mobile Responsive Home](./screenshots/10_mobile_home_402.png)

### 11. Live Compiled Dual-Core Split Reference
Real Microsoft Edge WebView2 on the left and real Mozilla Firefox embedded chromelessly on the right inside Vela's frameless Win32 window.

![Live Dual-Core Split View](./screenshots/11_live_dual_core_split.png)

## Measured v0.2.0 Performance (`dist/VelaBrowser/vela-browser.exe`, `3.48 MB`)

| State | Host | Chrome Core | Firefox Core | Total |
| :--- | ---: | ---: | ---: | ---: |
| Live E2E Startup (`verify_live_browser.py`) | 6.6 MB | 183.25 MB | 0.0 MB | 189.85 MB |
| RAM Probe Startup (`ram_probe.py`) | 6.6 MB | 183.1 MB | 0.0 MB | 189.7 MB |
| Chrome Core: 5 Tabs Awake | 7.4 MB | 347.6 MB | 0.0 MB | 355.0 MB |
| After Trim (4 Hib + 1 Active) | 7.4 MB | 273.9 MB | 0.0 MB | 281.3 MB |

IPC Probe (`ram_probe.py`): `n=20`, `errors=0`, `p50=3.31ms`, `p95=22.82ms`, `max=25.42ms`.
