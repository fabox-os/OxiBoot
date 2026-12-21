#!/usr/bin/env bash
# Builds OxiBoot-<version>-x86_64.AppImage from the release binary.
# Usage: APPIMAGETOOL=/path/to/appimagetool packaging/build-appimage.sh
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
cd "$here"
tool="${APPIMAGETOOL:-$(command -v appimagetool || true)}"
[ -x "${tool:-}" ] || { echo "set APPIMAGETOOL to an appimagetool binary" >&2; exit 1; }
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
cargo build --release
app="$here/target/appimage/OxiBoot.AppDir"
rm -rf "$app" && mkdir -p "$app/usr/bin"
install -Dm755 target/release/oxiboot "$app/usr/bin/oxiboot"
cp packaging/oxiboot.desktop "$app/oxiboot.desktop"
sed -i 's#^Exec=.*#Exec=oxiboot#' "$app/oxiboot.desktop"
cp assets/oxiboot-128.png "$app/oxiboot.png"
cp assets/oxiboot-128.png "$app/.DirIcon"
ln -s usr/bin/oxiboot "$app/AppRun"
mkdir -p dist
ARCH=x86_64 "$tool" --appimage-extract-and-run "$app" "dist/OxiBoot-${version}-x86_64.AppImage"
