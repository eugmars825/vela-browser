<p align="center">
  <img src="./assets/vela-icon.svg" alt="Vela Browser icon" width="84" height="84" />
</p>

<h1 align="center">Vela Browser (<code>v0.3.6</code>)</h1>

<p align="center">
  An Arc-style, ultra-low-RAM, cross-platform desktop browser (<strong>Windows 10/11, macOS, Linux</strong>) written in Rust with live <strong>Chrome Core / Gecko</strong> engine switching (uses the Mozilla Firefox browser), the <strong>Dust Slant</strong> default design system (with optional <strong>Sheer Glass</strong> &amp; native Win11 DWM / macOS <code>NSVisualEffectView</code> materials), and full old-browser data migration.
</p>

<p align="center">
  <a href="https://velabrowser.pages.dev/">Website</a> &middot;
  <a href="https://velabrowser.pages.dev/#hero-demo-video">Demo Reel</a> &middot;
  <a href="https://github.com/eugmars825/vela-browser/releases/latest">Download v0.3.6</a> &middot;
  <a href="./SCREENSHOTS.md">Screenshots</a> &middot;
  <a href="./CHANGELOG.md">Changelog</a>
</p>

![Vela Browser Home with Split View, Link-to-Right, Focus Curtain, Zoom Pill, and Live RAM HUD](./screenshots/02_home_split_zoom.png)

Watch the 15s 16:9 showcase reel on the [live website](https://velabrowser.pages.dev/#hero-demo-video) or open [vela-demo-16x9.mp4](./assets/vela-demo-16x9.mp4).

| Dust Slant Welcome Poster | Live Dual-Core Split (Chrome + Gecko) |
| :---: | :---: |
| ![Dust Slant Welcome](./screenshots/01_dust_slant_welcome.png) | ![Live Dual-Core Split](./screenshots/11_live_dual_core_split.png) |

## Why Switch to Vela

- **True Dual-Core Switching + Auto-Heal Fallback:** Switch any tab or Space between **Chrome Core** (OS-shared WebView2 on Windows; WebKit on macOS; WebKitGTK on Linux) and **Gecko** (pre-set automatically in the background, lazy-spawned via WebDriver BiDi + chromeless `userChrome.css`; embedded chromelessly on Windows and running in a paired window on macOS/Linux; uses the Mozilla Firefox browser) with cookie carry-over, Core Traffic Control domain rules, side-by-side **Compare Cores**, and a **Dual-Core Parity** inspector. When a page hits `>=3` runtime/console errors, **Auto-Heal** surfaces a 1-click prompt to reload it in the opposite core with cookies synced (and optionally saves an `Always` domain route rule).
- **4-Tier Ultra-Low-RAM Governor + Per-Host Policies:**
  1. **Active:** Normal memory priority (or pinned via `Never Sleep` per-host policy).
  2. **Soft Sleep:** `TrySuspend` for silent tabs (`MemoryUsageLevel::Low` for audio tabs; never mixed).
  3. **Deep Hibernation (`0 MB`):** Drops renderer WebView / closes BiDi context while preserving `{url, title, scrollY}`.
  4. **Idle Core Teardown (`0 MB`):** Shuts down Gecko when no Gecko tabs are awake, plus Win32 working-set trim, `Sleep Fast (30s)` per-host policy, and 1-click `Sleep Idle (>10m)`.
- **Link-to-Right Split View & Workspace Continuity:** Run 1-click **Split Search** across two search engines (`Alt+Enter` in Command Bar), toggle **Link-to-Right** (`Links` in Split View) so left-clicks on the primary pane open straight into the right pane, swap panes, toggle scroll sync, cycle split ratios (`50%` / `65%` / `35%`), and save/restore **Workspace Snapshots** at `0 MB` standby.
- **Shareable Zero-Secret Workspace Packs (`.vela-pack`):** Export or import a single Space with folders, tabs (restored at `0 MB` standby), Site Boosts, and optional custom theme. Strictly zero passwords, cookies, or browsing history are included.
- **Compact Focus Curtain (`Ctrl+Shift+F`):** Hide both sidebar and topbar for distraction-free reading and block configurable distraction domains while Focus Curtain is active. Press `Esc` or `Ctrl+Shift+F` to exit.
- **Privacy & RAM X-Ray ("Site Receipt"):** Inspect the exact tracker domains blocked on the current host, override the host's RAM policy (`Default`, `Never Sleep`, `Sleep Fast (30s)`), and wipe storage/prefs for that single host with 1-click `Clear Site Data`.
- **Dust Slant Default UI & Optional Sheer Glass (Win11 DWM & macOS `NSVisualEffectView`):** Ships with **Dust Slant** as the default theme across all 7 app shells and the website, alongside switchable **Sheer Glass** (`glass-dark` and `glass-light`) with unified slanted button geometry and vibrant `#ff4b0a` active fills. Supports 4 native Windows 11 DWM materials (**Mica**, **Mica Alt**, **Acrylic**, **Solid**) via `DwmExtendFrameIntoClientArea` / `DWMWA_SYSTEMBACKDROP_TYPE` AND 4 native macOS `NSVisualEffectView` materials (**Under Window**, **Sidebar**, **Frosted**, **Solid**, including macOS-only **Night Sky** glass with high-contrast `Frosted` scrims), with opaque/solid fallback on older Windows and Linux, pre-paint zero-flash HTML hydration, custom accessible glass dropdowns (`0` native `<select>`), and a strict 5-layer blur dose cap. **Night Sky**, **Warm Paper**, and the SQLite-backed **Custom Theme Builder** are also built in.
- **Omnibox Win32 Hide & History Hygiene:** Unconditional native HWND hiding (`hide_window_native`) ensures the topbar omnibox popup dismisses cleanly on `Enter`, `Escape`, blur, navigate, and webpage click (bypassing `tao` `WindowFlags::VISIBLE` caching), cancels stale 65ms debounce timers, prevents saving previous-page titles under new URLs in History, and deduplicates/hides error tabs (`Problem loading page`) in suggestions.
- **Site Boost Studio & Controls:** Per-host font overrides (`Default`, `Sans`, `Serif`, `Mono`, `Wide`), page tints (`None`, `Warm`, `Dim`, `Contrast`), custom CSS, Dark Page, persistent Element Zapper, Zoom %, Tracker Shield (EasyList/ABP + `Set` and `XHR` fallback + cookie banner auto-reject), Site Permissions (`camera`, `microphone`, `geolocation`, `notifications`, `clipboard`), and Compatibility Mode.
- **Native Capture, Encrypted Notes & Distiller:** Capture PNG screenshots (`Ctrl+Shift+S`, WebView2 `CapturePreview` + Gecko BiDi `captureScreenshot`) directly to Downloads or Encrypted Notes (`AES-256-GCM`), clip articles, or run the **Offline / Local Ollama / BYOK Page-to-Note Distiller**.
- **Privacy, OS Keyring Vault, Updates & Extensions:** Sealed 0-disk Private Space (zero SQLite/WAL traces), Encrypted Password Vault with in-page autofill and opt-in save prompts, OS Keyring vault key protection (**Windows DPAPI**, **macOS Keychain**, **Linux Secret Service**, with backward-compatible `Local 0600 File` fallback), portable **`.vela-vault`** encrypted backups (PBKDF2 + AES-256-GCM, optional Vault inclusion), opt-in launch update scan + 1-click SHA-256 verified **Download & Install** from GitHub Releases (**Settings > Updates & About** or Command Bar `> updates` / `> install update`, zero background telemetry), fail-closed `.crx`/ZIP extension archive validation, 1-click Chrome Web Store / Gecko `.xpi` installs, unpacked folder / `.xpi` loaders, custom JS/CSS userscripts, and an opt-in loopback-only local **MCP Server** (`127.0.0.1:3847/mcp`, never exposes Vault or Notes).
- **Cross-Platform Parity & Modular Architecture:** Native DevTools (`wry` `devtools` feature), native clipboard (`pbcopy` on macOS; `wl-copy`/`xclip`/`xsel` on Linux), page media mute controls, Linux `xdg-settings` default-browser integration, and modular `vela-app` source layout (`main.rs`, `cli.rs`, `assets.rs`, `state.rs`, `ipc.rs`, `distiller_client.rs`).
- **Full Old-Browser Migration:** Safe read-only shadow-copy import from **Chrome, Edge, Brave, Arc** (including `StorableSidebar.json` Spaces/Folders/Tabs), **Safari** (macOS), **Vivaldi, Opera/GX, Chromium, Firefox, Zen, LibreWolf, Floorp**, plus `bookmarks.html`, `passwords.csv`, and `cookies.txt`. Includes honest Windows `v20` App-Bound reporting, pre-import backup, and 1-click Undo rollback.

See [SCREENSHOTS.md](./SCREENSHOTS.md) for the full gallery across themes, Site Boost & Site Receipt, Workspace Packs & Snapshots, 220px sidebar mode, Extensions, Dual-Core Parity, and `402x874` mobile layout.

## Competitive Comparison (Vela vs Leading Alternatives)

| Capability | Vela | Arc | Zen | Brave | Cra | SearchBrowser | Zigzag |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **Dual-Core Live Switch (Chrome + Gecko) + Auto-Heal** | Yes (0 MB idle Gecko) | Chromium only | Gecko only | Chromium only | Chromium / single | Chromium / single | Single engine |
| **Idle / Standby RAM Control** | 4-tier governor + per-host policy (`201.2 MB` Win startup, `0.0 MB` Gecko) | Basic sleep | Gecko tab unload | Memory Saver | Minimalist shell | Tab-focused | Lightweight |
| **Split Workflows** | Compare Cores + Split Search + Link-to-Right + Sync Scroll + Parity | Basic Split View | Split View | Basic Split View | Minimal | Link-to-right split | Minimal |
| **Local-First Privacy & Sharing** | 0-disk Private Space, Site Receipt, `.vela-vault`, zero-secret `.vela-pack` | Cloud account required | Standard profiles | Built-in Shields | Lightweight | Search-first | Local-focused |
| **Focus Curtain + Distraction Blocker** | `Ctrl+Shift+F` + domain blocker | Focus-ish sidebar hide | Compact mode | No built-in blocker | Minimal UI | Search focus | Minimal UI |
| **Old-Browser Migration + Undo** | 12 browsers + HTML/CSV/cookies + 1-click Undo | Basic import | Firefox import | Chromium import | Basic | Basic | Basic |
| **Cross-Platform Desktop** | Windows 10/11, macOS, Linux (native Rust shell, `4.18 MB` Win / `4.88 MB` macOS) | macOS (Win sunsetting) | Win, macOS, Linux | Win, macOS, Linux | Narrower | Narrower | Narrower |

Notes: Competitor descriptions reflect publicly known capabilities at the time of writing (`2026-12-27`). Vela metrics reflect measured `v0.3.6` release binary sizes and `ram_probe.py` RAM figures on Windows 11 and macOS `26.7.5`.

## Measured Performance (`v0.3.6`)

Measured on Windows 11 `target/release/vela-browser.exe` (`4.18 MB`, `4,386,816` bytes, thin LTO, stripped) and macOS `26.7.5` `Vela.app` (`4.88 MB` signed binary, `61.96 MB` host startup):

| Benchmark | Host | Chrome Core | Gecko | Total | Notes |
| :--- | ---: | ---: | ---: | ---: | :--- |
| RAM Probe Startup (`ram_probe.py`) | 7.7 MB | 193.4 MB | 0.0 MB | 201.2 MB | 0 awake, 5 hibernated |
| Chrome Core: 5 Tabs Awake | 7.8 MB | 337.0 MB | 0.0 MB | 344.9 MB | Active benchmark load |
| After Trim (4 Hib + 1 Active) | 7.7 MB | 266.6 MB | 0.0 MB | 274.4 MB | Reclaimed 70.5 MB |
| macOS Host Startup | 61.96 MB | N/A | 0.0 MB | 61.96 MB | Standby Gecko at 0 MB |

IPC Probe (`ram_probe.py`, Windows 11): `n=20`, `errors=0`, `p50=11.82ms`, `p95=32.05ms`, `max=36.62ms` (macOS: `p50=0.31ms`, `p95=0.41ms`).

## Download Prebuilt Release

Prebuilt binaries for Windows, macOS (universal), and Linux are published on GitHub Releases:

- **Latest Release:** https://github.com/eugmars825/vela-browser/releases/latest
- **Assets:** Windows `.zip`, macOS universal `.dmg`, Linux `.tar.gz`, and `SHA256SUMS.txt`

Binaries are currently **not signed or notarized** with an Apple Developer ID or Windows Authenticode certificate while optional signing hooks remain in place. The macOS universal `.dmg` is **ad-hoc signed** for Apple Silicon and Intel, so macOS Gatekeeper will warn on first launch after a normal browser download. Verify downloads against `SHA256SUMS.txt` before running.

### macOS Safe First-Launch Steps (Gatekeeper)
1. Download `vela-browser-v0.3.6-macos-universal.dmg` from GitHub Releases and verify its checksum:
   ```bash
   shasum -a 256 ~/Downloads/vela-browser-v0.3.6-macos-universal.dmg
   ```
2. Open the DMG and drag **Vela.app** into `/Applications`.
3. **GUI option:** Try opening Vela once, dismiss the Gatekeeper prompt, then open **System Settings > Privacy & Security**, scroll down, and click **Open Anyway**.
4. **Terminal option:** Remove the quarantine flag from the app you just verified:
   ```bash
   xattr -dr com.apple.quarantine /Applications/Vela.app
   ```

## Quick Start

### Windows 10 / 11
Build and package the portable bundle (`dist\VelaBrowser\vela-browser.exe`):
```powershell
powershell -ExecutionPolicy Bypass -File scripts/build_windows.ps1
dist\VelaBrowser\Launch_Vela.cmd
```
Requires Microsoft Edge WebView2 Runtime (preinstalled on Windows 11). Vela also sets up Gecko automatically in the background when online (`0 MB` when idle). Uses the Mozilla Firefox browser.

### macOS 12+
```bash
./scripts/build_macos.sh
open dist/Vela.app
```
To build a `.dmg` installer (with optional `APPLE_SIGN_IDENTITY` signing and `APPLE_NOTARY_PROFILE` notarization):
```bash
./scripts/package_macos_dmg.sh
```

### Linux (X11 & Wayland)
```bash
sudo apt-get install -y libgtk-3-dev libwebkit2gtk-4.1-dev libjavascriptcoregtk-4.1-dev libsoup-3.0-dev libssl-dev pkg-config
./scripts/build_linux.sh
./dist/VelaBrowser-linux/bin/vela-browser
```

## Keyboard Shortcuts & CLI Flags

| Shortcut | Action |
| :--- | :--- |
| `Ctrl+L` / `Alt+D` | Focus active URL bar (Topbar or Sidebar) with inline omnibox |
| `Ctrl+K` | Open Floating Command Bar (`>` actions, `@bangs`, `Alt+Enter` split search) |
| `Ctrl+T` / `Ctrl+W` / `Ctrl+Shift+T` | New tab / Close tab / Reopen closed tab (25-tab undo stack) |
| `Ctrl+N` | New browser window |
| `Ctrl+B` | Toggle full sidebar / `64px` mini rail |
| `Ctrl+Shift+F` | Toggle Focus Curtain (hides chrome + blocks distraction domains) |
| `Ctrl+Shift+N` | Toggle Encrypted Side-by-Side Notes |
| `Ctrl+Shift+E` | Switch active tab between Chrome Core and Gecko |
| `Ctrl+Shift+R` | Toggle theme-aware Reader Mode |
| `Ctrl+Shift+S` | Capture page screenshot PNG (Downloads + optional Note attachment) |
| `Ctrl+Shift+P` | Toggle sealed 0-disk Private Space |
| `Ctrl+D` / `Ctrl+F` / `Ctrl+P` | Bookmark / Live Find with counter / Print or Save as PDF |
| `F11` / `Esc` | Toggle / Exit fullscreen or Focus Curtain |
| `F12` / `Ctrl+Shift+I` | Open Developer Tools |

All shortcuts can be customized in **Settings > Keyboard Shortcuts**.

CLI flags:
- `--data-dir <path>`: Isolate SQLite database and engine profiles (portable mode).
- `--automation-port <port>`: Opt-in loopback-only (`127.0.0.1`) control API for automated QA (disabled by default).

## Verification

```powershell
cargo test --workspace --release
python tests/ui_qa.py
python tests/verify_live_browser.py dist/VelaBrowser/vela-browser.exe
python tests/ram_probe.py dist/VelaBrowser/vela-browser.exe
```

## License

Licensed under the **MIT + NO CLAUDE License (MITNC-1.0)** (`LicenseRef-MITNC-1.0`). See [LICENSE](./LICENSE) for full terms.
