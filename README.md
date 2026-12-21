# Tuxus Boot

**Create bootable USB drives on Linux.** Tuxus Boot writes disk images to a USB stick or SD card,
formats drives, and checks them for fake or failing flash. It is a native desktop app written in
Rust with [egui](https://github.com/emilk/egui), with a dark navy and orange interface and a
language picker (24 languages, detected from your system).

<p align="center">
  <img src="docs/screenshot.png" alt="Tuxus Boot main window" width="420">
</p>

## About the name

Tuxus Boot started life as **Rufus for Linux**: a Rust port of the core of
[Rufus](https://github.com/pbatard/rufus), the well-known Windows tool for making bootable USB
drives. Rufus has no Linux version, so this project brings the same job to Linux users.

It has since been renamed **Tuxus Boot** (formerly "Rufus for Linux" / `rufus-rs`) because it is its
own application with its own interface, and it is not affiliated with or endorsed by the Rufus
project or its author. Rufus is credited as the upstream inspiration, and because this code is
derived from it, the license stays the same: GPL-3.0 (see `LICENSE`).

## What it does

- **Write an image** (ISO, IMG, raw) to a drive, byte for byte. Compressed images
  (gz, bz2, xz, zst) are decompressed on the fly.
- **Verify** every byte after writing, by reading the drive back.
- **Format** a drive: FAT32, exFAT, NTFS, ext2/3/4 or Btrfs, with an MBR or GPT partition table.
- **Checksums** of an image: MD5, SHA-1, SHA-256, SHA-512.
- **Drive health test**: a destructive read/write test that finds fake-capacity or failing flash.
- **Safety:** system disks are locked out, and mounted partitions of the target are unmounted first.
- **Languages:** English, Português, Español, Français, Українська, Norsk, Nederlands, 简体中文, 日本語,
  한국어, Deutsch, Italiano, Русский, Polski, Türkçe, Svenska, Dansk, Suomi, Čeština, Română, Magyar,
  Ελληνικά, Bahasa Indonesia and Tiếng Việt. It follows your OS language by default; change it under
  the gear (Settings) button.

## Install and run

Requires `polkit` (for `pkexec`), `util-linux`, and the tools for the file systems you format
(`dosfstools`, `exfatprogs`, `ntfs-3g`, `e2fsprogs`, `btrfs-progs`).

```sh
cargo run --release              # run from source
cargo test                       # run the tests
packaging/build-deb.sh           # build target/debian/tuxus-boot_<version>_<arch>.deb
APPIMAGETOOL=/path/to/appimagetool packaging/build-appimage.sh   # build dist/Tuxus-Boot-<version>-x86_64.AppImage
```

The app asks for your password through `pkexec` only when it needs to write to a drive.

## Design

- The GUI runs unprivileged. Disk operations run in `tuxus-boot --worker` (via `pkexec`), which
  takes one JSON job on stdin and streams JSON events on stdout. Closing stdin cancels.
- The worker re-validates the target with sysfs and refuses disks holding `/`, `/boot`, `/home`,
  `/usr`, `/var` or swap.
- Source layout: `app.rs` (UI), `theme.rs` (look, icons, window chrome), `i18n.rs` and `strings.rs`
  (translations), `device.rs`, `image.rs`, `hash.rs`, `worker.rs` (disk work), `runner.rs` (worker
  process).

## What came over from Rufus

| Rufus feature | Here |
|---|---|
| Device list (`dev.c`, `drive.c`) | sysfs + mountinfo (`device.rs`) |
| DD/ISO-hybrid image writing, compressed images (`bled`) | `worker.rs`, `image.rs` (gz/bz2/xz/zst) |
| Verify after write | byte-for-byte read-back |
| Format FAT32/exFAT/NTFS/ext4, MBR/GPT (`format*.c`) | `sfdisk` + `mkfs.*` |
| Checksums MD5/SHA-1/256/512 (`hash.c`) | `hash.rs` |
| Bad-blocks / fake-drive test (`badblocks.c`) | pattern write/read-back |

## Not included

Linux only. Things that depend on Windows, or are not done yet: Windows ISO extraction/WIM,
Windows To Go, Windows 11 bypass options, UEFI:NTFS, DOS/FreeDOS, Syslinux/GRUB installation for
non-hybrid ISOs, VHD/FFU, persistence partitions, SMART, ISO download and update checks.
