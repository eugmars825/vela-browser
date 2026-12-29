#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

cargo test --workspace --release
cargo build --release -p vela-app

DIST="$ROOT/dist/VelaBrowser-linux"
mkdir -p "$DIST/bin" "$DIST/share/applications"
cp "$ROOT/target/release/vela-browser" "$DIST/bin/vela-browser"
chmod +x "$DIST/bin/vela-browser"

cat > "$DIST/share/applications/vela-browser.desktop" << 'EOF'
[Desktop Entry]
Name=Vela Browser
Comment=Arc-style dual-core (WebKitGTK + Gecko) ultra-low-RAM browser
Exec=vela-browser %u
Terminal=false
Type=Application
Categories=Network;WebBrowser;
MimeType=text/html;x-scheme-handler/http;x-scheme-handler/https;x-scheme-handler/about;x-scheme-handler/unknown;
StartupWMClass=vela-browser
EOF

echo "Packaged Linux bundle at: $DIST"
echo "System deps required at runtime: libgtk-3-0 libwebkit2gtk-4.1-0 (optional: firefox, chromium)"
