#!/usr/bin/env bash
# Builds OxiBoot.app (SwiftUI front-end + Rust core) and OxiBoot-<version>-macos.dmg/.zip.
# Run on macOS with Xcode command line tools and Rust (rustup) installed.
set -euo pipefail
export MACOSX_DEPLOYMENT_TARGET=13.0
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"

echo "==> Rust core (universal static library)"
rustup target add aarch64-apple-darwin x86_64-apple-darwin
for t in aarch64-apple-darwin x86_64-apple-darwin; do
  cargo build --release --lib --no-default-features --target "$t"
done
mkdir -p target/universal
lipo -create \
  target/aarch64-apple-darwin/release/liboxiboot_core.a \
  target/x86_64-apple-darwin/release/liboxiboot_core.a \
  -output target/universal/liboxiboot_core.a

echo "==> Swift app"
cd macos
swift build -c release --arch arm64 --arch x86_64 -Xlinker "-L$root/target/universal"
bin="$(swift build -c release --arch arm64 --arch x86_64 --show-bin-path)/OxiBoot"
cd "$root"

echo "==> App bundle"
app="$root/dist/OxiBoot.app"
rm -rf "$app" && mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$bin" "$app/Contents/MacOS/OxiBoot"
cp macos/packaging/oxiboot.icns "$app/Contents/Resources/oxiboot.icns"
sed "s/@VERSION@/$version/g" macos/packaging/Info.plist > "$app/Contents/Info.plist"
# Ad-hoc signature (no Apple developer account): first launch needs right-click > Open.
codesign --force --deep --sign - "$app"

echo "==> Disk image and zip"
stage="$root/dist/dmg-stage"
rm -rf "$stage" && mkdir -p "$stage"
cp -R "$app" "$stage/"
ln -s /Applications "$stage/Applications"
hdiutil create -volname OxiBoot -srcfolder "$stage" -ov -format UDZO "$root/dist/OxiBoot-$version-macos.dmg"
rm -rf "$stage"
(cd "$root/dist" && ditto -c -k --keepParent OxiBoot.app "OxiBoot-$version-macos.zip")
ls -la "$root/dist"
