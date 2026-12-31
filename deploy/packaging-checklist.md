# Vela Browser Cross-Platform Packaging Checklist (`v0.3.6`)

## Supported OS Targets
- **Windows 10 / 11 (`x86_64-pc-windows-msvc`)**
  - Uses OS-shared Microsoft Edge WebView2 Runtime (`wry 0.58.2`) for Chrome Core.
  - Pre-set **Gecko** (uses the Mozilla Firefox browser; `userChrome.css` + WebDriver BiDi) embedded via Win32 `JobObject` + `SetParent` (`SyncedOverlay` fallback); automatic background setup anchored to Mozilla's primary OpenPGP key.
  - Default **Dust Slant** theme, plus switchable **Sheer Glass** (`glass-dark` / `glass-light`) with 4 native Windows 11 DWM surface materials (**Mica**, **Mica Alt**, **Acrylic**, **Solid**) via `DwmExtendFrameIntoClientArea` + `DWMWA_SYSTEMBACKDROP_TYPE` (build `>= 22621`), pre-paint zero-flash HTML hydration, custom accessible glass dropdowns (`0` native `<select>`), unified slanted `polygon()` buttons with `#ff4b0a` glass accents, `420ms` paint-only crossfade & `60fps` click-wave, strict 5-layer blur dose cap, and opaque/solid fallback on older Windows.
  - Preserved switchable **Night Sky**, **Warm Paper**, and **Custom Theme Builder**.
  - Vault key protection: **Windows DPAPI** (`DPAPI1:`).
  - Package with `scripts/build_windows.ps1` -> `dist/VelaBrowser/vela-browser.exe`.
  - Optional Authenticode signing hook in `.github/workflows/build-release.yml` via `WINDOWS_CERT_PFX` and `WINDOWS_CERT_PASSWORD` secrets (unsigned CI remains green when unset).
- **macOS 12+ (`aarch64-apple-darwin` & `x86_64-apple-darwin`, universal via `lipo`)**
  - Uses `tao` + `wry` (`WKWebView`, `devtools` feature enabled) + pre-set **Gecko** (uses the Mozilla Firefox browser; paired separate window via WebDriver BiDi; `CdpChromeClient` in `vela-core` is not yet wired into `vela-app`).
  - Native platform parity: `pbcopy` clipboard, `open_devtools()`, media mute (`audio,video`), System Settings default-browser handoff.
  - Theme parity: Default **Dust Slant** theme, plus native macOS behind-window frosted glass (`NSVisualEffectView`, `supports_native_glass = true`) with 4 materials (**Under Window**, **Sidebar**, **Frosted**, **Solid**) across **Glass Dark**, **Glass Light**, and macOS-only **Night Sky** glass; custom accessible glass dropdowns (`0` native `<select>`), **Warm Paper**, and **Custom Theme Builder**.
  - Vault key protection: **macOS Keychain** (`/usr/bin/security`, `KEYCHAIN1:`) with backward-compatible **Local 0600 File** fallback (`MODE600:`).
  - Package `.app` with `scripts/build_macos.sh` -> `dist/Vela.app`.
  - Package `.dmg` with `scripts/package_macos_dmg.sh` -> `dist/VelaBrowser-${VERSION}-macos.dmg` (supports optional `APPLE_SIGN_IDENTITY` codesign and `APPLE_NOTARY_PROFILE` notarization + stapling).
- **Linux (`x86_64-unknown-linux-gnu`, X11 & Wayland)**
  - Uses GTK3 `Fixed` multi-webview container (`webkit2gtk-4.1`, `devtools` feature enabled) + pre-set **Gecko** (uses the Mozilla Firefox browser; paired separate window via WebDriver BiDi; `CdpChromeClient` in `vela-core` is not yet wired into `vela-app`).
  - CI build deps in `.github/workflows/build-release.yml` include `libssl-dev` (required by `native-tls`).
  - Native platform parity: `wl-copy`/`xclip`/`xsel` clipboard, `open_devtools()`, media mute (`audio,video`), `xdg-settings` default-browser check/set.
  - Theme parity: Default **Dust Slant** theme, plus switchable **Sheer Glass** with opaque/solid fallback (`supports_native_glass = false`), custom accessible glass dropdowns (`0` native `<select>`), **Night Sky**, **Warm Paper**, and **Custom Theme Builder**.
  - Vault key protection: **Linux Secret Service** (`secret-tool`, `SECRET1:`) with backward-compatible **Local 0600 File** fallback (`MODE600:`).
  - Package with `scripts/build_linux.sh` -> `dist/VelaBrowser-linux/` (includes MIME handler and `StartupWMClass` desktop metadata).

## Release Automation & Distribution
- Tag-gated GitHub Release publishing (`publish-release` on `refs/tags/v*`) packages Windows `.zip`, macOS universal `.dmg` (`Vela.app` with `Vela.icns`, ad-hoc signed for Apple Silicon & Intel, `/Applications` drag-and-drop), Linux `.tar.gz`, and `SHA256SUMS.txt` using idempotent `gh release view` / `gh release upload --clobber` / `gh release create`.
- `.github/workflows/release-please.yml` uses manual `workflow_dispatch` until `Allow GitHub Actions to create and approve pull requests` is enabled in repository settings.
- Opt-in GitHub Releases update scanner and 1-click verified Download & Install runs from Settings > Updates & About (`Scan for New Versions on Launch`, `Scan for Updates`, `Download & Install vX.Y.Z` with live progress bar and `Cancel`) or Command Bar (`> updates`, `> install update`), anchored to official GitHub Releases HTTPS hosts, mandatory `SHA256SUMS.txt` verification, ZIP/tar path-traversal guards, macOS read-only DMG mount + `codesign --verify --deep --strict` (no `xattr -cr`), env-var-only rollback swapper (`.old` / `.prev`) preserving `--data-dir` / `--no-single-instance`, and automatic `.part` cleanup on error or cancel.

## Safety & Hygiene (`v0.3.6` Checklist)
- [x] Fresh `v0.3.6` verified: `75/75` Win tests (`2+7+66`), `76/76` macOS tests (`2+7+67`), `40/40` UI QA (`0` native `<select>`, `5` themes x `13` views, `0` blur-cap errors), `14/14` website QA (`7/7` HTTP 200), `0` clippy errors, `0` warnings in `updater.rs`, `4.18 MB` Win exe (`4,386,816` bytes) / `5,088,912` bytes unsigned macOS binary, plus live E2E proof on Windows 11 & macOS `26.7.5` (live GitHub scan, tampered SHA-256 fail-closed, mid-stream cancel, live swap & relaunch)
- [x] NOT TESTED caveats documented: Linux runtime swap, Windows ARM64, Apple Silicon native, metered hardware, Touch ID
- [ ] Cross-platform CI green across Windows (`windows-latest`), macOS universal (`macos-15`), and Ubuntu Linux (`ubuntu-22.04`) via `.github/workflows/build-release.yml`
- [x] Zero lingering `vela-browser.exe` or managed `firefox.exe` processes requirement documented
- [x] No real user profiles accessed during tests (synthetic mock profiles only)
- [x] Fail-closed `.crx`/ZIP extension path-traversal validation enabled
- [x] OS Keyring vault protection (DPAPI / Keychain / Secret Service + `Local 0600 File` fallback)
- [x] Prior `v0.2.0` baseline verified (CI run `51885363557`): `0` warnings, `28/28` Rust tests, `25/25` UI QA (`3 themes x 13 views`, `Windows DPAPI` verified), contrast checks `40/40` app + `43/43` docs, `32/32` live E2E (`visible_toplevel_leaks=0`, `caption=1px`), `3.48 MB` exe (`3,649,536` bytes), `ram_probe.py` Startup `189.7 MB` (`FF 0.0 MB`), 5-Tabs `355.0 MB`, Post-Trim `281.3 MB` (`-73.7 MB`), IPC `p50=3.31ms` / `p95=22.82ms` / `max=25.42ms`
