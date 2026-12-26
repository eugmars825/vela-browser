#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

cargo test --workspace --release
cargo build --release -p vela-app

VERSION="$(grep -m1 '^version = ' "$ROOT/Cargo.toml" | sed 's/.*"\(.*\)".*/\1/')"
if [ -z "$VERSION" ]; then
  echo "Failed to read version from $ROOT/Cargo.toml" >&2
  exit 1
fi

APP_DIR="$ROOT/dist/Vela.app/Contents"
mkdir -p "$APP_DIR/MacOS" "$APP_DIR/Resources"
cp "$ROOT/target/release/vela-browser" "$APP_DIR/MacOS/vela-browser"
chmod +x "$APP_DIR/MacOS/vela-browser"

cat > "$APP_DIR/Info.plist" << EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Vela</string>
  <key>CFBundleDisplayName</key><string>Vela Browser</string>
  <key>CFBundleIdentifier</key><string>app.vela.browser</string>
  <key>CFBundleVersion</key><string>${VERSION}</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
  <key>CFBundleExecutable</key><string>vela-browser</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF

echo "Packaged macOS app bundle at: $ROOT/dist/Vela.app"
