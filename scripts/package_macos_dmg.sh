#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

"$ROOT/scripts/build_macos.sh"

VERSION="$(grep -m1 '^version = ' "$ROOT/Cargo.toml" | sed 's/.*"\(.*\)".*/\1/')"
if [ -z "$VERSION" ]; then
  echo "Failed to read version from $ROOT/Cargo.toml" >&2
  exit 1
fi

APP_PATH="$ROOT/dist/Vela.app"
DMG_PATH="$ROOT/dist/VelaBrowser-${VERSION}-macos.dmg"

if [ -n "${APPLE_SIGN_IDENTITY:-}" ]; then
  codesign --force --deep --options runtime --timestamp --sign "$APPLE_SIGN_IDENTITY" "$APP_PATH"
else
  echo "Unsigned local build (APPLE_SIGN_IDENTITY not set)"
fi

STAGE="$(mktemp -d "${TMPDIR:-/tmp}/vela-dmg.XXXXXX")"
trap 'rm -rf "$STAGE"' EXIT
cp -R "$APP_PATH" "$STAGE/Vela.app"
ln -s /Applications "$STAGE/Applications"

rm -f "$DMG_PATH"
hdiutil create -volname "Vela Browser" -srcfolder "$STAGE" -ov -format UDZO "$DMG_PATH"

if [ -n "${APPLE_SIGN_IDENTITY:-}" ] && [ -n "${APPLE_NOTARY_PROFILE:-}" ]; then
  xcrun notarytool submit "$DMG_PATH" --keychain-profile "$APPLE_NOTARY_PROFILE" --wait
  xcrun stapler staple "$DMG_PATH"
fi

echo "Packaged macOS DMG at: $DMG_PATH"
