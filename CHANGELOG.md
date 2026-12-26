# Changelog

All notable changes to Vela Browser are documented in this file.

## [0.3.0] - 2026-12-26

### Sheer Achromatic Glass & Native Windows 11 DWM
- **Sheer Achromatic Glass Default Theme:** Switched default theme to `glass-dark` with `glass-light` companion across all 7 app shells (`crates/vela-app/wwwroot/styles/tokens.css`, `shell.css`) using 8-mode glass tokens (`glass-dark` / `glass-light` x `mica` / `mica-alt` / `acrylic` / `solid`), upright Segoe UI Variable typography, 6-tier radius scale, blue-glass primary CTAs and active chips, and frosted neutral secondary surfaces.
- **Native Windows 11 DWM Backdrop Switching:** Added Windows 11 (`build >= 22621`) DWM material switching via `DwmExtendFrameIntoClientArea` and `DWMWA_SYSTEMBACKDROP_TYPE` supporting **Mica** (`DWMSBT_MAINWINDOW`), **Mica Alt** (`DWMSBT_TABBEDWINDOW`), **Acrylic** (`DWMSBT_TRANSIENTWINDOW`), and **Solid** (`DWMSBT_NONE`), wired through `set_window_material` IPC, `supports_native_glass` state reporting, `WindowEvent::Focused(true)` restoration, and opaque/solid fallback on older Windows, macOS, and Linux.
- **Pre-Paint Zero-Flash HTML Hydration:** Updated `make_protocol_handler(appearance)` to inject live `data-theme`, `data-material`, and `data-native-glass` attributes into served HTML before first paint, applied window material before creating chrome WebViews, and gated CSS transitions behind `data-motion-ready="true"` after initial layout ticks.
- **Custom Accessible Glass Dropdowns:** Added `crates/vela-app/wwwroot/js/glass-select.js` and replaced all native `<select>` elements (`0` native `<select>` across the app UI) with keyboard-navigable `role="combobox"` / `role="listbox"` popovers, viewport-safe flip/clamp positioning, `<label for>` click-bounce guard, and reduced-motion support.
- **Strict 5-Layer Blur Dose Cap:** Restricted `backdrop-filter: blur(22px) saturate(140%)` to `.glass-menu`, `.ctx-menu`, `.omni-dropdown`, `.cmd-shell`, and `.toast-bar` (cleared to `none` in `solid` mode), with zero backdrop blur on cards, tiles, or the sidebar rail.
- **Preserved Switchable Themes:** Kept **Dust Slant**, **Night Sky**, **Warm Paper**, and the SQLite-backed **Custom Theme Builder** fully switchable alongside Glass Dark and Glass Light, mapping legacy `dark`/`light` IDs to `glass-dark`/`glass-light`.
- **Sheer Glass Website Redesign:** Updated `docs/` to default `glass-dark` / `mica` styling with 5-theme and 4-material switchers persisted in `localStorage`, calm sheer glass hero sheet, blue-glass CTAs, strict header/drawer/lightbox blur cap, and responsive `v0.3.0` copy.
- **Verification Note:** Exact fresh `v0.3.0` binary size, RAM figures, and automated test counts are stamped by `glass-verifier`.

## [0.2.0] - 2026-12-26

### Wave T-016 Upgrades
- **OS Keyring Vault Protection:** Added macOS Keychain (`security`) and Linux Secret Service (`secret-tool`) storage for vault keys alongside Windows DPAPI, with backward-compatible `Local 0600 File` fallback. Exposed `VelaDatabase::vault_key_backend()` and surfaced key protection status in Settings > Vault & Data Migration.
- **macOS & Linux Native Platform Parity:** Enabled `wry` `devtools` feature (`open_devtools()`), native clipboard (`pbcopy` on macOS; `wl-copy`/`xclip`/`xsel` on Linux), page media mute controls (`audio,video`), `xdg-settings` default-browser integration on Linux, and System Settings handoff on macOS.
- **Modular `vela-app` Architecture:** Split `crates/vela-app/src/main.rs` into focused submodules (`main.rs`, `cli.rs`, `assets.rs`, `distiller_client.rs`, `state.rs`, `ipc.rs`) with zero behavior change.
- **Release Packaging & Signing Hooks:** Added `scripts/package_macos_dmg.sh` for `.dmg` packaging with optional `APPLE_SIGN_IDENTITY` codesign and `APPLE_NOTARY_PROFILE` notarization hooks, secret-gated Windows Authenticode signing in `.github/workflows/build-release.yml`, idempotent `publish-release` asset upload/creation, and manual `workflow_dispatch` trigger on `release-please.yml` until repo PR-creation permissions are enabled.

### Wave T-015 Upgrades
- **Unified Dust Slant Styling:** Standardized design tokens (`--radius-xs`, `--radius-pill`, button rhythm, parallelogram chips, accent bars, and elevated shadows) across all 7 app shells and the website, removing ad-hoc inline button/layout style overrides.
- **Extension Security Hardening:** Added fail-closed `.crx`/ZIP archive path-traversal validation when loading extension archives.
- **Tracker Shield Fallback:** Added `Set` + `XHR` tracker shield fallback coverage.
- **Opt-In Update Checker:** Added manual "Check for Updates" against GitHub Releases in Settings and Command Bar (`> updates`), with zero background telemetry.
- **Release Automation & Packaging:** Added macOS universal binary creation (`lipo`) and artifact upload on `macos-15-intel`, tag-gated GitHub Release publishing with `SHA256SUMS.txt` (avoiding self-hashing), `release-please` automation (`release-please.yml`, `release-please-config.json`, `.release-please-manifest.json`), dynamic `Cargo.toml` version extraction for macOS `Info.plist`, and Linux MIME handler plus `StartupWMClass` desktop metadata.

## [0.1.0] - 2026-12-25

### Features
- **Cross-Platform Native Rust Shell:** Built with `tao 0.38`, `wry 0.58.2`, and bundled `rusqlite` targeting **Windows 10/11, macOS, and Linux** (`3.47 MB` stripped release binary). Single-instance URL CLI handoff, HKCU default-browser registration on Windows, persistent window geometry and sidebar width, `Ctrl+N` new window, and GTK `Fixed` / `build_gtk` fixes across Command Bar and floating Peek/Mini windows on Linux.
- **Flagship Differentiators (Wave T-012):**
  - **Auto-Heal Core Fallback:** Detects `>=3` runtime/console errors per load and shows a 1-click banner (plus Mini Rail indicator) to reload in the opposite core with cookies synced and optional `Always` domain route rule.
  - **Link-to-Right Split Mode:** Adds `Links` toggle inside Split View so left-clicks in the primary pane open straight into the secondary right pane.
  - **Privacy & RAM X-Ray ("Site Receipt"):** Shows exact blocked tracker domains per host, per-host RAM policy (`Default`, `Never Sleep`, `Sleep Fast (30s)`), and 1-click `Clear Site Data` for that host only.
  - **Compact Focus Curtain (`Ctrl+Shift+F`):** Hides sidebar and topbar across all views, exits via `Esc` or `Ctrl+Shift+F`, and blocks configurable distraction domains while active.
  - **Shareable Workspace Packs (`.vela-pack`):** Exports and imports a single Space with folders, tabs at `0 MB` standby, Site Boosts, and optional custom theme with strictly zero passwords, cookies, or browsing history.
- **Dust Slant Design System & Multi-Theme Studio:** Centralized CSS tokens (`crates/vela-app/wwwroot/styles/tokens.css`) shipping **Dust Slant** (default), **Night Sky**, **Warm Paper**, and a SQLite-backed **Custom Theme Builder**. Verified zero contrast, focus, accessibility, or overflow errors across 3 themes x 12 views and `402x874` / `200%` zoom reflow.
- **Arc & Holsu-Style Workspace UX:** Always-pinned resizable sidebar (`200-360px`) with `64px` mini rail toggle (`Ctrl+B`), sidebar URL bar mode with scheme stripping and ellipsis, 6-column nav strip, Pinned Essentials, Spaces with default core and icon customization, color-coded collapsible folders, Today auto-archive (`12h`) with History Pocket and Undo toast, 25-tab closed undo stack (`Ctrl+Shift+T`), live inline omnibox autocomplete (`ArrowDown`/`Enter` acceptance), drag-to-reorder tabs, cross-Space Move to Space, Close Other Tabs, inline audio mute controls, Mini Sidebar audio/vault/heal indicators, live Zoom % pill reset, bottom-left hover URL preview pill, `F11`/HTML5 fullscreen with `Esc` exit, `Ctrl+P` Print/PDF, and `F12` DevTools.
- **Live Dual-Core Switching & Dev Parity:** Switch any tab or Space between **Chrome Core** (OS-shared WebView2 on Windows; CDP Chromium on macOS/Linux) and **Firefox Core** (lazy-spawned Mozilla Firefox via WebDriver BiDi + chromeless `userChrome.css`, dropping to `0.0 MB` when idle). Includes Core Traffic Control domain routing rules, cookie-synced **Compare Cores** Split View, `Swap Split`, `Sync Scroll`, split ratio cycling (`50%` / `65%` / `35%`), 1-click **Split Search** (`Alt+Enter`), and a **Dual-Core Parity** inspector (saveable to Encrypted Notes).
- **4-Tier Ultra-Low-RAM Governor:** Active, Soft Sleep (`TrySuspend` / `LowMemoryTarget` mutual exclusion for audio tabs), Deep Hibernation (`0 MB`), and Idle Core Teardown (`0 MB` Firefox) plus Win32 `EmptyWorkingSet` trim and 1-click `Sleep Idle (>10m)`.
- **Site Boost Studio & Controls:** Per-host Font Override (`Default`, `Sans`, `Serif`, `Mono`, `Wide`), Page Tint (`None`, `Warm`, `Dim`, `Contrast`), Custom CSS (`#vela-boost`), Dark Page, persistent Element Zapper, Zoom %, Tracker Shield (EasyList/ABP + cookie banner auto-reject), WebView2 Site Permissions (`camera`, `microphone`, `geolocation`, `notifications`, `clipboard`), Compatibility Mode, live Find with match counter, and DOM-preserving theme-aware Reader Mode.
- **Workspace Continuity, Capture & Encrypted Vault:** Workspace Session Snapshots (`save`, `restore` at `0 MB` standby, `delete`) backed by `.vela-vault` encrypted export/import (PBKDF2 + AES-256-GCM). Native PNG Page Capture (`Ctrl+Shift+S`, WebView2 `CapturePreview` + Firefox BiDi `captureScreenshot`) saved to Downloads and optionally attached to Encrypted Notes (`AES-256-GCM`). Includes Clip Article, **Offline / Ollama / BYOK Page-to-Note Distiller**, Password Vault with in-page autofill and opt-in save prompts, Sealed 0-disk Private Space, Bookmark delete controls, and Custom Keyboard Shortcuts remapper.
- **Extensions & Opt-In MCP Server:** 1-click Chrome Web Store / Firefox AMO installs, unpacked folder and `.xpi` loaders, custom JS/CSS userscripts, Extension Pin Bar, and an opt-in loopback-only local MCP Server (`127.0.0.1:3847/mcp`, never exposes Vault or Notes).
- **Full Old-Browser Data Migration:** Shadow-copied read-only migration for Chrome, Edge, Brave, Arc (`StorableSidebar.json` Spaces/Folders/Tabs), Safari (`Bookmarks.plist` + `History.db`), Vivaldi, Opera/GX, Chromium, Firefox, Zen, LibreWolf, Floorp, plus universal `bookmarks.html`, `passwords.csv`, and Netscape `cookies.txt` with honest Windows `v20` App-Bound reporting, pre-import backup, and 1-click Undo rollback.

### Polish & Hygiene
- Added `Ctrl+Shift+F` / `Cmd+Shift+F` shortcut in shared `ipc.js`, fixed overlay scroll reset when switching views, updated All Tabs standby badge to `0 MB`, added `%` unit on topbar split ratio button, tightened Auto-Heal banner copy for `256px` sidebar, and enforced `overflow: hidden` / `-ms-overflow-style: none` on `.sb-dock` / `.space-dots`.
- Verified `24/24` Rust tests (`0` warnings), `22/22` Playwright UI QA (`0` errors across 3 themes x 12 views), `31/31` live Windows E2E checks (`visible_toplevel_leaks=0`, `0` lingering processes), and `185.6 MB` startup RAM (`0.0 MB` Firefox standby).

### Licensing & CI
- Adopted **MIT + NO CLAUDE License (MITNC-1.0)** in `LICENSE` and Cargo workspace manifests.
- Updated GitHub Actions CI (`.github/workflows/build-release.yml`) to build and test on push/PR across `windows-latest`, `macos-latest` (`arm64` and `x64` cross-target, replacing deprecated `macos-13`), and `ubuntu-22.04`.
