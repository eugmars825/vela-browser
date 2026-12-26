#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

if [ -n "${VELA_BIN:-}" ] && [ -f "$VELA_BIN" ]; then
  BIN_SRC="$VELA_BIN"
else
  cargo test --workspace --release
  cargo build --release -p vela-app
  BIN_SRC="$ROOT/target/release/vela-browser"
fi

VERSION="$(grep -m1 '^version = ' "$ROOT/Cargo.toml" | sed 's/.*"\(.*\)".*/\1/')"
if [ -z "$VERSION" ]; then
  echo "Failed to read version from $ROOT/Cargo.toml" >&2
  exit 1
fi

rm -rf "$ROOT/dist/Vela.app"
APP_DIR="$ROOT/dist/Vela.app/Contents"
mkdir -p "$APP_DIR/MacOS" "$APP_DIR/Resources"
cp "$BIN_SRC" "$APP_DIR/MacOS/vela-browser"
chmod +x "$APP_DIR/MacOS/vela-browser"

ICON_ENTRY=""
ICON_PNG="$ROOT/assets/vela-icon.png"
if [ -f "$ICON_PNG" ] && command -v sips >/dev/null 2>&1 && command -v iconutil >/dev/null 2>&1; then
  ICONSET_TMP="$(mktemp -d "${TMPDIR:-/tmp}/vela-icon.XXXXXX")"
  ICONSET="$ICONSET_TMP/Vela.iconset"
  mkdir -p "$ICONSET"
  for sz in 16 32 128 256 512; do
    sips -z "$sz" "$sz" "$ICON_PNG" --out "$ICONSET/icon_${sz}x${sz}.png" >/dev/null
    sz2=$((sz * 2))
    sips -z "$sz2" "$sz2" "$ICON_PNG" --out "$ICONSET/icon_${sz}x${sz}@2x.png" >/dev/null
  done
  iconutil -c icns "$ICONSET" -o "$APP_DIR/Resources/Vela.icns"
  rm -rf "$ICONSET_TMP"
  ICON_ENTRY="  <key>CFBundleIconFile</key><string>Vela.icns</string>"
fi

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
${ICON_ENTRY}
  <key>CFBundleURLTypes</key>
  <array>
    <dict>
      <key>CFBundleURLName</key><string>Web URL</string>
      <key>CFBundleURLSchemes</key>
      <array>
        <string>http</string>
        <string>https</string>
      </array>
    </dict>
  </array>
</dict>
</plist>
EOF

echo "Packaged macOS app bundle at: $ROOT/dist/Vela.app"
