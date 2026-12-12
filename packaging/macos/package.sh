#!/usr/bin/env bash
# Builds Sayzap.app (universal: Apple silicon + Intel) and Sayzap-macOS-universal.dmg.
#
#   packaging/macos/package.sh [--arch native|universal] [--out DIR]
#
# Signing (all optional; without them the app is ad-hoc signed and Gatekeeper will warn):
#   MACOS_SIGN_IDENTITY   "Developer ID Application: Your Name (TEAMID)"
#   APPLE_ID, APPLE_TEAM_ID, APPLE_APP_PASSWORD   → notarize and staple the .dmg
# Updates (optional override; defaults to the embedded update public key):
#   SAYZAP_UPDATE_PUBLIC_KEY   (64 hex chars)
set -euo pipefail
cd "$(dirname "$0")/../.."
ROOT=$(pwd)
ARCH=universal
OUT="$ROOT/packaging/out"
while [[ $# -gt 0 ]]; do
  case "$1" in
    --arch) ARCH="$2"; shift 2 ;;
    --out) OUT="$2"; shift 2 ;;
    *) echo "unknown option $1"; exit 2 ;;
  esac
done
VERSION=$(grep -m1 '^version' Cargo.toml | sed 's/.*"\(.*\)"/\1/')
BUILD=${SAYZAP_BUILD_NUMBER:-$(git rev-list --count HEAD 2>/dev/null || echo 1)}
APP="$OUT/Sayzap.app"
ICONSET="$OUT/Sayzap.iconset"
STAGE="$OUT/dmg-stage"
trap 'rm -rf "$ICONSET" "$STAGE"' EXIT
mkdir -p "$OUT"

build_arch() {
  local triple=$1
  local flags=""
  if [[ $triple == x86_64-* ]]; then
    # Every Mac that runs macOS 13 has AVX2/FMA (Kaby Lake or newer).
    flags="-C target-feature=+avx2,+fma,+f16c,+bmi2"
  fi
  echo "==> building $triple"
  RUSTFLAGS="$flags" MACOSX_DEPLOYMENT_TARGET=13.0 cargo build --release --target "$triple" -p sayzap-engine --features metal
  RUSTFLAGS="$flags" MACOSX_DEPLOYMENT_TARGET=13.0 cargo build --release --target "$triple" -p sayzap
}

if [[ $ARCH == universal ]]; then
  build_arch aarch64-apple-darwin
  build_arch x86_64-apple-darwin
else
  build_arch "$(rustc -vV | sed -n 's/host: //p')"
fi

echo "==> assembling $APP"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources/licenses"
for bin in sayzap sayzap-engine; do
  if [[ $ARCH == universal ]]; then
    lipo -create -output "$APP/Contents/MacOS/$bin" "target/aarch64-apple-darwin/release/$bin" "target/x86_64-apple-darwin/release/$bin"
  else
    cp "target/$(rustc -vV | sed -n 's/host: //p')/release/$bin" "$APP/Contents/MacOS/$bin"
  fi
done

# Icon
rm -rf "$ICONSET"; mkdir -p "$ICONSET"
for s in 16 32 128 256 512; do
  cp "assets/icons/icon-$s.png" "$ICONSET/icon_${s}x${s}.png"
  d=$((s * 2)); cp "assets/icons/icon-$d.png" "$ICONSET/icon_${s}x${s}@2x.png"
done
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/Sayzap.icns"
rm -rf "$ICONSET"

# Bundled resources: the voice-activity model and license texts.
cp crates/sayzap/resources/ggml-silero-v6.2.0.bin "$APP/Contents/Resources/"
if [[ $ARCH == universal ]]; then
  python3 scripts/release/rust-licenses.py --target aarch64-apple-darwin --out "$APP/Contents/Resources/licenses/RUST_CRATES.md"
  python3 scripts/release/rust-licenses.py --target x86_64-apple-darwin --out /dev/null
else
  python3 scripts/release/rust-licenses.py --target "$(rustc -vV | sed -n 's/host: //p')" --out "$APP/Contents/Resources/licenses/RUST_CRATES.md"
fi
cp THIRD_PARTY_NOTICES.md "$APP/Contents/Resources/licenses/"
cp crates/sayzap-whisper-sys/vendor/whisper.cpp/LICENSE "$APP/Contents/Resources/licenses/whisper.cpp-LICENSE.txt"
cp crates/sayzap/assets/fonts/OFL-*.txt "$APP/Contents/Resources/licenses/"
cp LICENSE "$APP/Contents/Resources/licenses/LICENSE.txt"

# CFBundleShortVersionString must be numeric ("1.0.0"); the pre-release tag stays in the
# version string the app shows and the update check compares.
SHORT_VERSION=${VERSION%%-*}
sed -e "s/@VERSION@/$SHORT_VERSION/g" -e "s/@BUILD@/$BUILD/g" packaging/macos/Info.plist > "$APP/Contents/Info.plist"
printf 'APPL????' > "$APP/Contents/PkgInfo"

echo "==> signing"
ENT=packaging/macos/entitlements.plist
if [[ -n "${MACOS_SIGN_IDENTITY:-}" ]]; then
  codesign --force --timestamp --options runtime --entitlements "$ENT" --sign "$MACOS_SIGN_IDENTITY" "$APP/Contents/MacOS/sayzap-engine"
  codesign --force --timestamp --options runtime --entitlements "$ENT" --sign "$MACOS_SIGN_IDENTITY" "$APP"
else
  echo "    (no MACOS_SIGN_IDENTITY: ad-hoc signature; Gatekeeper will warn on other Macs)"
  codesign --force --sign - --entitlements "$ENT" "$APP/Contents/MacOS/sayzap-engine"
  codesign --force --sign - --entitlements "$ENT" "$APP"
fi
codesign --verify --deep --strict "$APP"

echo "==> dmg"
DMG="$OUT/Sayzap-macOS-$ARCH.dmg"
rm -rf "$STAGE" "$DMG"; mkdir -p "$STAGE"
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
# An explicit size: hdiutil's own estimate for -srcfolder is sometimes too small ("No space left").
SIZE_MB=$(( $(du -sm "$STAGE" | cut -f1) + 24 ))
hdiutil create -quiet -volname "Sayzap" -srcfolder "$STAGE" -fs HFS+ -size "${SIZE_MB}m" -ov -format UDZO -imagekey zlib-level=9 "$DMG"
rm -rf "$STAGE"
if [[ -n "${MACOS_SIGN_IDENTITY:-}" ]]; then
  codesign --force --timestamp --sign "$MACOS_SIGN_IDENTITY" "$DMG"
fi
if [[ -n "${APPLE_ID:-}" && -n "${APPLE_TEAM_ID:-}" && -n "${APPLE_APP_PASSWORD:-}" ]]; then
  echo "==> notarizing"
  xcrun notarytool submit "$DMG" --apple-id "$APPLE_ID" --team-id "$APPLE_TEAM_ID" --password "$APPLE_APP_PASSWORD" --wait
  xcrun stapler staple "$DMG"
fi
ls -la "$DMG"
echo "$DMG"
