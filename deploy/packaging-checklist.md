# Vela Browser Cross-Platform Packaging Checklist

## Supported OS Targets
- **Windows 10 / 11 (`x86_64-pc-windows-msvc`)**
  - Uses OS-shared Microsoft Edge WebView2 Runtime (`wry 0.58.2`) for Chrome Core.
  - Embeds system Mozilla Firefox (`userChrome.css` + WebDriver BiDi) via Win32 `JobObject` + `SetParent` (`SyncedOverlay` fallback).
  - Package with `scripts/build_windows.ps1` -> `dist/VelaBrowser/vela-browser.exe` (`3.47 MB`).
- **macOS 12+ (`aarch64-apple-darwin` & `x86_64-apple-darwin`)**
  - Uses `tao` + `wry` (`WKWebView`) + BiDi Firefox Core (`CdpChromeClient` in `vela-core` is not yet wired into `vela-app`).
  - Package with `scripts/build_macos.sh` -> `dist/Vela.app`.
  - Code signing & notarization deferred until release credentials are supplied.
- **Linux (`x86_64-unknown-linux-gnu`, X11 & Wayland)**
  - Uses GTK3 `Fixed` multi-webview container (`webkit2gtk-4.1`) + BiDi Firefox Core (`CdpChromeClient` in `vela-core` is not yet wired into `vela-app`).
  - Package with `scripts/build_linux.sh` -> `dist/VelaBrowser-linux/`.

## Safety & Hygiene (T-012 Verified on Windows)
- [x] All Rust unit & protocol tests green (`cargo test --workspace --release`: `24/24` PASS, `0` warnings)
- [x] Playwright UI QA green (`tests/ui_qa.py`: `22/22` PASS, `0` errors across 3 themes x 12 views)
- [x] Live desktop E2E QA green (`tests/verify_live_browser.py`: `31/31` PASS, `visible_toplevel_leaks=0`)
- [x] Real RAM benchmark recorded (`tests/ram_probe.py`: `185.6 MB` startup, `0.0 MB` Firefox standby, `276.7 MB` post-trim, IPC `p50=3.44ms`, `p95=24.41ms`)
- [x] Zero lingering `vela-browser.exe` or managed `firefox.exe` processes
- [x] No real user profiles accessed during tests (synthetic mock profiles only)
- [ ] Cross-platform CI green across Windows, macOS (`arm64`/`x64`), and Ubuntu Linux (`.github/workflows/build-release.yml`)
