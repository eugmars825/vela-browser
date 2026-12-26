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
DMG_PATH="${VELA_DMG_OUT:-$ROOT/dist/VelaBrowser-${VERSION}-macos.dmg}"

if [ -n "${APPLE_SIGN_IDENTITY:-}" ]; then
  codesign --force --deep --options runtime --timestamp --sign "$APPLE_SIGN_IDENTITY" "$APP_PATH"
else
  echo "Ad-hoc signing local build (APPLE_SIGN_IDENTITY not set)"
  codesign --force --deep --sign - "$APP_PATH"
fi
codesign --verify --deep --strict "$APP_PATH"

STAGE="$(mktemp -d "${TMPDIR:-/tmp}/vela-dmg.XXXXXX")"
trap 'rm -rf "$STAGE"' EXIT
cp -R "$APP_PATH" "$STAGE/Vela.app"
ln -s /Applications "$STAGE/Applications"

mkdir -p "$(dirname "$DMG_PATH")"
rm -f "$DMG_PATH"
for attempt in 1 2 3; do
  if hdiutil create -volname "Vela Browser" -srcfolder "$STAGE" -fs HFS+ -ov -format UDZO "$DMG_PATH"; then
    break
  fi
  if [ "$attempt" -eq 3 ]; then
    echo "hdiutil create failed after 3 attempts" >&2
    exit 1
  fi
  sleep 2
done
hdiutil verify "$DMG_PATH"

if [ -n "${APPLE_SIGN_IDENTITY:-}" ] && [ -n "${APPLE_NOTARY_PROFILE:-}" ]; then
  xcrun notarytool submit "$DMG_PATH" --keychain-profile "$APPLE_NOTARY_PROFILE" --wait
  xcrun stapler staple "$DMG_PATH"
fi

echo "Packaged macOS DMG at: $DMG_PATH"
