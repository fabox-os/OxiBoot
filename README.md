<p align="center">
  <img src="docs/logo.png" alt="OxiBoot logo" width="160">
</p>

<h1 align="center">OxiBoot</h1>

<p align="center">
  <b>A fast, native bootable-USB creator written in Rust, for Linux, macOS and Windows.</b>
</p>

<p align="center">
  Write and verify ISO and IMG images, format drives, and catch fake or failing flash,<br>
  in 24 languages, with a Rust core shared by every platform.
</p>

<p align="center">
  <a href="https://github.com/fabox-os/OxiBoot/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/fabox-os/OxiBoot/ci.yml?branch=main&label=CI&logo=github"></a>
  <a href="https://github.com/fabox-os/OxiBoot/releases/latest"><img alt="release" src="https://img.shields.io/github/v/release/fabox-os/OxiBoot?label=release&color=f0741e"></a>
  <a href="LICENSE"><img alt="license" src="https://img.shields.io/badge/license-GPL--3.0-blue"></a>
  <img alt="rust" src="https://img.shields.io/badge/rust-1.85%2B-d95a0c?logo=rust">
  <img alt="platforms" src="https://img.shields.io/badge/platforms-Linux%20%7C%20macOS%20%7C%20Windows-444">
  <img alt="languages" src="https://img.shields.io/badge/languages-24-2c3655">
</p>

<p align="center">
  <a href="https://www.opensourcealternatives.to"><img src="https://www.opensourcealternatives.to/badge-osa.svg" alt="As seen on Open Source Alternatives"></a>
</p>

<p align="center">
  <a href="https://fabox-os.github.io/OxiBoot/">Website</a> &bull;
  <a href="https://github.com/fabox-os/OxiBoot/releases/latest">Download</a> &bull;
  <a href="#what-it-does">Features</a> &bull;
  <a href="#platforms">Platforms</a> &bull;
  <a href="#install-and-run-linux">Build from source</a> &bull;
  <a href="#design">Design</a> &bull;
  <a href="CHANGELOG.md">Changelog</a>
</p>

---

**Create bootable USB drives on Linux, macOS and Windows.** OxiBoot writes disk images to a USB stick or SD card,
formats drives, and checks them for fake or failing flash. It is a native desktop app with a dark navy and orange
interface and a language picker (24 languages, detected from your system). The Linux and Windows versions are written
in Rust with [egui](https://github.com/emilk/egui); the macOS version is a native SwiftUI app on the same Rust core.

<p align="center">
  <img src="docs/screenshot-linux.png" alt="OxiBoot main window on Linux" width="420">
</p>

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

## Platforms

| Platform | Status |
|---|---|
| Linux (x86-64) | Available now: AppImage, `.deb`, `.rpm` and `.tar.gz` |
| macOS (Apple Silicon and Intel) | **Experimental preview**: native SwiftUI app, `.dmg` and `.zip` in the [releases](https://github.com/fabox-os/OxiBoot/releases) |
| Windows 10 and 11 (x86-64) | **Experimental preview**: portable `.zip` with `oxiboot.exe` in the [releases](https://github.com/fabox-os/OxiBoot/releases) |

OxiBoot is a cross-platform project built around a shared Rust core: drive handling, image
writing and verifying, checksums and the 24 languages. Linux and Windows use an egui window; macOS
uses a native SwiftUI window on the same core.

The **macOS preview** has been built and its tests pass on a Mac, but it has not been tried with
real drives yet, and it is only ad-hoc signed (right-click the app, then Open, the first time).
Test with a spare USB stick.

The **Windows preview** is the egui app with a Windows drive backend (PowerShell disk discovery, UAC
prompt, sector-aligned raw writes). It runs and draws correctly (checked under Wine) but has not
been tried with real drives either, and the `.exe` is not code-signed, so SmartScreen will warn.
It formats FAT32, exFAT and NTFS.

## Install and run (Linux)

Requires `polkit` (for `pkexec`), `util-linux`, and the tools for the file systems you format
(`dosfstools`, `exfatprogs`, `ntfs-3g`, `e2fsprogs`, `btrfs-progs`).

```sh
cargo run --release              # run from source
cargo test                       # run the tests
packaging/build-deb.sh           # build target/debian/oxiboot_<version>_<arch>.deb
APPIMAGETOOL=/path/to/appimagetool packaging/build-appimage.sh   # build dist/OxiBoot-<version>-x86_64.AppImage
```

The app asks for your password through `pkexec` only when it needs to write to a drive.

## Design

- The GUI runs unprivileged. Disk operations run in `oxiboot --worker` (via `pkexec`), which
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

Things that are not done yet: macOS and Windows builds (in development), and these Rufus-style extras: Windows ISO extraction/WIM,
Windows To Go, Windows 11 bypass options, UEFI:NTFS, DOS/FreeDOS, Syslinux/GRUB installation for
non-hybrid ISOs, VHD/FFU, persistence partitions, SMART, ISO download and update checks.

## License

GPL-3.0, see `LICENSE`.
