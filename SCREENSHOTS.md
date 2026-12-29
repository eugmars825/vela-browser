# Vela Browser Screenshots

Verified gallery for **Vela Browser v0.3.5** (`4.15 MB` Windows exe / `4.88 MB` macOS signed binary). **Dust Slant** is the default primary theme across all 7 app shells and the website, with switchable **Sheer Glass** (`glass-dark` and `glass-light`) featuring unified slanted button geometry, `#ff4b0a` active fills, 4 native Windows 11 DWM materials (**Mica**, **Mica Alt**, **Acrylic**, **Solid**), 4 native macOS `NSVisualEffectView` materials (**Under Window**, **Sidebar**, **Frosted**, **Solid**, including macOS-only **Night Sky** glass), pre-paint zero-flash HTML hydration, custom accessible glass dropdowns (`0` native `<select>`), and a strict 5-layer blur dose cap, alongside **Night Sky**, **Warm Paper**, and the **Custom Theme Builder**.

## Reference Gallery (`v0.3.5`)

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
Baseline-aligned curated `Install Chrome` / `Install Gecko` store cards above demoted local unpacked folder and `.xpi` loaders and custom JS/CSS userscripts.

![Extensions Manager](./screenshots/08_extensions_manager.png)

### 9. Dual-Core Parity Inspector (`1280x820`)
Side-by-side Chrome Core vs Gecko metrics (`Title`, `Viewport`, `Scroll Height`, `DOM Nodes`, `Images`, `Console Errors`) with `Save Report to Note`.

![Dual-Core Parity Inspector](./screenshots/09_dual_core_parity.png)

### 10. Mobile Responsive Home (`402x874`)
Single-row scrollable nav bar with right-edge fade, `>=44px` tap targets, icon-only `Split` search button, and zero horizontal overflow.

![Mobile Responsive Home](./screenshots/10_mobile_home_402.png)

### 11. Live Compiled Dual-Core Split Reference
Real Microsoft Edge WebView2 on the left and real Mozilla Firefox embedded chromelessly on the right inside Vela's frameless Win32 window.

![Live Dual-Core Split View](./screenshots/11_live_dual_core_split.png)

### 12. Sheer Glass Light Home (`1280x820`)
Cool silver-sky light glass companion theme with frosted cards, hairline specular edges, and bold Dust Slant orange controls.

![Glass Light Mica Home](./screenshots/12_glass_light_home.png)

### 13. Sheer Glass Dark Welcome (`1280x820`)
Calm frosted obsidian welcome poster with centered Dust Slant orange `Start` disc and live RAM breakdown.

![Glass Dark Mica Welcome](./screenshots/13_glass_dark_welcome.png)

## Measured Performance (`v0.3.5`)

Measured on Windows 11 `target/release/vela-browser.exe` (`4.15 MB`, `4,349,440` bytes) and macOS `26.7.5` `Vela.app` (`4.88 MB` signed binary, `61.96 MB` host startup):

| State | Host | Chrome Core | Gecko | Total |
| :--- | ---: | ---: | ---: | ---: |
| RAM Probe Startup (`ram_probe.py`) | 7.7 MB | 193.4 MB | 0.0 MB | 201.2 MB |
| Chrome Core: 5 Tabs Awake | 7.8 MB | 337.0 MB | 0.0 MB | 344.9 MB |
| After Trim (4 Hib + 1 Active) | 7.7 MB | 266.6 MB | 0.0 MB | 274.4 MB |
| macOS Host Startup | 61.96 MB | N/A | 0.0 MB | 61.96 MB |

IPC Probe (`ram_probe.py`, Windows 11): `n=20`, `errors=0`, `p50=11.82ms`, `p95=32.05ms`, `max=36.62ms` (macOS: `p50=0.31ms`, `p95=0.41ms`).
