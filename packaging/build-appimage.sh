#!/usr/bin/env bash
# Builds Tuxus-Boot-<version>-x86_64.AppImage from the release binary.
# Usage: APPIMAGETOOL=/path/to/appimagetool packaging/build-appimage.sh
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
cd "$here"
tool="${APPIMAGETOOL:-$(command -v appimagetool || true)}"
[ -x "${tool:-}" ] || { echo "set APPIMAGETOOL to an appimagetool binary" >&2; exit 1; }
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
cargo build --release
app="$here/target/appimage/Tuxus-Boot.AppDir"
rm -rf "$app" && mkdir -p "$app/usr/bin"
install -Dm755 target/release/tuxus-boot "$app/usr/bin/tuxus-boot"
cp packaging/tuxus-boot.desktop "$app/tuxus-boot.desktop"
sed -i 's#^Exec=.*#Exec=tuxus-boot#' "$app/tuxus-boot.desktop"
cp assets/tuxus-boot-128.png "$app/tuxus-boot.png"
cp assets/tuxus-boot-128.png "$app/.DirIcon"
ln -s usr/bin/tuxus-boot "$app/AppRun"
mkdir -p dist
ARCH=x86_64 "$tool" --appimage-extract-and-run "$app" "dist/Tuxus-Boot-${version}-x86_64.AppImage"
