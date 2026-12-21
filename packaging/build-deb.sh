#!/usr/bin/env bash
# Builds tuxus-boot_<version>_<arch>.deb from the release binary.
# Usage: packaging/build-deb.sh   (run from anywhere)
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
cd "$here"

version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
arch="$(dpkg --print-architecture)"
pkg="tuxus-boot"
stage="$here/target/debian/${pkg}_${version}_${arch}"
out="$here/target/debian/${pkg}_${version}_${arch}.deb"

cargo build --release
rm -rf "$stage"
install -Dm755 target/release/tuxus-boot "$stage/usr/bin/tuxus-boot"
strip --strip-unneeded "$stage/usr/bin/tuxus-boot"
install -Dm644 packaging/tuxus-boot.desktop "$stage/usr/share/applications/tuxus-boot.desktop"
install -Dm644 assets/tuxus-boot-128.png "$stage/usr/share/icons/hicolor/128x128/apps/tuxus-boot.png"
install -Dm644 LICENSE.txt "$stage/usr/share/doc/$pkg/copyright"
install -Dm644 README.md "$stage/usr/share/doc/$pkg/README.md"

mkdir -p "$stage/DEBIAN"
cat > "$stage/DEBIAN/control" <<CTRL
Package: $pkg
Version: $version
Section: utils
Priority: optional
Architecture: $arch
Maintainer: Tuxus Boot <noreply@localhost>
Depends: libc6, liblzma5, libgcc-s1, pkexec | policykit-1, util-linux, udisks2, libxkbcommon0, libwayland-client0, libx11-6, libvulkan1, libgl1
Recommends: dosfstools, exfatprogs, ntfs-3g, e2fsprogs, btrfs-progs
Installed-Size: $(du -sk "$stage/usr" | cut -f1)
Description: Create bootable USB drives (Linux port of Rufus)
 Tuxus Boot writes disk images (raw, gzip/bzip2/xz/zstd compressed) to
 USB drives, verifies the write, formats drives (FAT32, exFAT, NTFS, ext2/3/4,
 btrfs) with MBR or GPT, runs bad-block tests and computes checksums.
 Disk operations are performed by a privileged helper started through pkexec.
CTRL

dpkg-deb --root-owner-group --build "$stage" "$out" >/dev/null
echo "Built: $out"
