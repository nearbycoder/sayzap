#!/usr/bin/env bash
# Builds Sayzap-Linux-x86_64.AppImage and Sayzap-Linux-amd64.deb (run on Ubuntu 22.04 or newer).
#
#   packaging/linux/package.sh [--no-vulkan] [--out DIR]
#
# Needs: cargo, cmake, clang, libxkbcommon-dev, libwayland-dev, libasound2-dev, dpkg-deb,
# and (unless --no-vulkan) a Vulkan SDK (glslc + headers) so ggml can build its Vulkan backend.
set -euo pipefail
cd "$(dirname "$0")/../.."
ROOT=$(pwd)
OUT="$ROOT/packaging/out"
FEATURES="vulkan,dynamic-backends"
while [[ $# -gt 0 ]]; do
  case "$1" in
    --no-vulkan) FEATURES="dynamic-backends"; shift ;;
    --out) OUT="$2"; shift 2 ;;
    *) echo "unknown option $1"; exit 2 ;;
  esac
done
VERSION=$(grep -m1 '^version' Cargo.toml | sed 's/.*"\(.*\)"/\1/')
APPID=io.github.nearbycoder.Sayzap
mkdir -p "$OUT"

echo "==> building (engine features: $FEATURES)"
cargo build --release -p sayzap-engine --features "$FEATURES"
cargo build --release -p sayzap

stage_payload() {
  # $1 = directory that receives the binaries, libraries, backends and resources
  local d="$1"
  mkdir -p "$d/resources" "$d/licenses"
  cp target/release/sayzap "$d/"
  scripts/stage-engine.sh --require-dynamic target/release "$d"
  cp crates/sayzap/resources/ggml-silero-v6.2.0.bin "$d/resources/"
  cp THIRD_PARTY_NOTICES.md "$d/licenses/"
  python3 scripts/release/rust-licenses.py --target x86_64-unknown-linux-gnu --out "$d/licenses/RUST_CRATES.md"
  cp crates/sayzap-whisper-sys/vendor/whisper.cpp/LICENSE "$d/licenses/whisper.cpp-LICENSE.txt"
  cp crates/sayzap/assets/fonts/OFL-*.txt "$d/licenses/"
  cp LICENSE "$d/licenses/LICENSE.txt"
  strip --strip-unneeded "$d/sayzap" "$d/sayzap-engine" 2>/dev/null || true
}

install_shared() {
  # $1 = prefix root (AppDir or deb root), $2 = Exec command for the desktop file
  local r="$1" exec_cmd="$2"
  mkdir -p "$r/usr/share/applications" "$r/usr/share/metainfo"
  sed -e "s|@EXEC@|$exec_cmd|" packaging/linux/sayzap.desktop > "$r/usr/share/applications/$APPID.desktop"
  sed -e "s|@VERSION@|$VERSION|" -e "s|@DATE@|$(date +%Y-%m-%d)|" packaging/linux/metainfo.xml > "$r/usr/share/metainfo/$APPID.metainfo.xml"
  for s in 16 32 48 64 128 256 512; do
    mkdir -p "$r/usr/share/icons/hicolor/${s}x${s}/apps"
    cp "assets/icons/icon-$s.png" "$r/usr/share/icons/hicolor/${s}x${s}/apps/$APPID.png"
  done
}

STAGE="$OUT/payload-stage"
DEB="$OUT/deb-root"
APPDIR="$OUT/Sayzap.AppDir"
trap 'rm -rf "$STAGE" "$DEB" "$APPDIR"' EXIT

echo "==> staging payload"
rm -rf "$STAGE"
stage_payload "$STAGE"

# ---------------------------------------------------------------- .deb
echo "==> deb"
rm -rf "$DEB"
mkdir -p "$DEB/opt/sayzap" "$DEB/usr/bin"
cp -a "$STAGE/." "$DEB/opt/sayzap/"
ln -s /opt/sayzap/sayzap "$DEB/usr/bin/sayzap"
install_shared "$DEB" "/opt/sayzap/sayzap"
mkdir -p "$DEB/DEBIAN"
DEBVER=$(echo "$VERSION" | sed 's/-/~/')
INSTALLED=$(du -sk "$DEB" | cut -f1)
cat > "$DEB/DEBIAN/control" <<EOF
Package: sayzap
Version: $DEBVER
Section: utils
Priority: optional
Architecture: amd64
Installed-Size: $INSTALLED
Depends: libc6 (>= 2.35), libgcc-s1, libstdc++6, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libasound2 | libasound2t64, libx11-6, libxcursor1, libxi6, libxrandr2, libxtst6
Recommends: libvulkan1, mesa-vulkan-drivers, xdg-desktop-portal
Maintainer: nearbycoder <10525357+nearbycoder@users.noreply.github.com>
Homepage: https://nearbycoder.github.io/sayzap-site/
Description: On-device voice dictation for any app
 Hold a key, speak, and clean punctuated text appears in whatever app has
 focus. Speech recognition and cleanup run locally; nothing leaves your
 computer. Free and open source (MIT).
EOF
cat > "$DEB/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q /usr/share/applications || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t /usr/share/icons/hicolor || true
exit 0
EOF
cp "$DEB/DEBIAN/postinst" "$DEB/DEBIAN/postrm"
chmod 755 "$DEB/DEBIAN/postinst" "$DEB/DEBIAN/postrm"
dpkg-deb --root-owner-group --build "$DEB" "$OUT/Sayzap-Linux-amd64.deb"
rm -rf "$DEB"

# ---------------------------------------------------------------- AppImage
echo "==> AppImage"
rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/lib/sayzap" "$APPDIR/usr/bin"
cp -a "$STAGE/." "$APPDIR/usr/lib/sayzap/"
ln -s ../lib/sayzap/sayzap "$APPDIR/usr/bin/sayzap"
install_shared "$APPDIR" "sayzap"
cp "$APPDIR/usr/share/applications/$APPID.desktop" "$APPDIR/$APPID.desktop"
cp assets/icons/icon-256.png "$APPDIR/$APPID.png"
cp assets/icons/icon-256.png "$APPDIR/.DirIcon"
cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/lib/sayzap/sayzap" "$@"
EOF
chmod +x "$APPDIR/AppRun"
APPIMAGETOOL_VERSION="1.9.1"
APPIMAGETOOL_URL="https://github.com/AppImage/appimagetool/releases/download/${APPIMAGETOOL_VERSION}/appimagetool-x86_64.AppImage"
APPIMAGETOOL_SHA256="ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0"
TOOLS_CACHE="${SAYZAP_TOOLS_CACHE:-$OUT}"
mkdir -p "$TOOLS_CACHE"
TOOL="$TOOLS_CACHE/appimagetool-${APPIMAGETOOL_VERSION}-x86_64.AppImage"
verify_appimagetool() {
  local sum
  sum=$(sha256sum < "$1" | cut -d' ' -f1)
  [[ "$sum" == "$APPIMAGETOOL_SHA256" ]]
}
if [[ ! -x "$TOOL" ]] || ! verify_appimagetool "$TOOL"; then
  rm -f "$TOOL" "$TOOL.part"
  curl -fsSL --retry 3 --retry-delay 2 -o "$TOOL.part" "$APPIMAGETOOL_URL"
  verify_appimagetool "$TOOL.part" || { echo "FAIL: appimagetool SHA-256 mismatch" >&2; rm -f "$TOOL.part"; exit 1; }
  chmod +x "$TOOL.part"
  mv "$TOOL.part" "$TOOL"
fi
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$TOOL" --no-appstream "$APPDIR" "$OUT/Sayzap-Linux-x86_64.AppImage"
rm -rf "$APPDIR" "$STAGE"
ls -la "$OUT"/Sayzap-Linux-*
