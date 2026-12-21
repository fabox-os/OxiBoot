# Changelog

All notable changes to OxiBoot are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

Nothing yet.

## [0.1.0] - 2026-12-21

First public release.

### About

OxiBoot creates bootable USB drives. The release is for Linux (x86_64), and it also ships
**experimental previews for macOS and Windows** (see "Previews" below). It is a native Rust
application, licensed GPL-3.0.

### Added

**Writing and formatting**
- Write ISO, IMG and raw disk images to a drive byte for byte.
- Read compressed images (gzip, bzip2, xz, zstd) without unpacking them first.
- Verify every byte after writing by reading the drive back.
- Format a drive as FAT32, exFAT, NTFS, ext2, ext3, ext4 or Btrfs, with an MBR or GPT partition
  table, a choice of target system (BIOS, UEFI or both), cluster size and volume label, and quick
  format.
- Power the drive off when finished.
- Checksums for an image: MD5, SHA-1, SHA-256 and SHA-512.
- Drive test: a destructive read/write pattern test for fake-capacity or failing flash, with 1 to 4
  passes. It can also run before a write ("Drive Health").
- Image details in the UI: ISO 9660 or raw, size, compression, and a warning when a write would be
  unsafe.

**Safety**
- The interface runs unprivileged. Disk work runs in a separate `oxiboot --worker` process
  started through `pkexec`, so your password is only asked for when a drive is written.
- The worker checks the target again and refuses disks that hold `/`, `/boot`, `/home`, `/usr`,
  `/var` or swap. System disks are locked in the UI.
- Mounted partitions of the target are unmounted first.
- A confirmation dialog before anything is erased, and a Cancel button during a job.
- Drive list refreshes automatically; internal drives are hidden unless you ask for them.

**Interface**
- Dark navy and orange design with rounded cards, numbered steps (Target Drive, Source, Options),
  a status line, a progress bar, and a log panel with a copy button.
- Custom title bar with minimise, maximise and close buttons. The window can be dragged and resized
  from its edges.
- Vector icons drawn in code; checkboxes, switches, dropdowns and buttons styled to match.
- Application icon in the window, taskbar and header.

**Settings and languages**
- Settings window, opened from the gear button in the header.
- 24 languages: English, Português, Español, Français, Українська, Norsk, Nederlands, 简体中文,
  日本語, 한국어, Deutsch, Italiano, Русский, Polski, Türkçe, Svenska, Dansk, Suomi, Čeština, Română,
  Magyar, Ελληνικά, Bahasa Indonesia and Tiếng Việt.
- The system language is detected on first start, and you can pick another one from the dropdown.
  The choice is saved to `~/.config/oxiboot/language`.
- Noto Sans is used when installed, with a system font fallback for Chinese, Japanese and Korean.

**Packaging**
- `.deb` (Debian, Ubuntu), `.rpm` (Fedora, openSUSE), an `.AppImage` and a `.tar.gz` for any distro,
  all x86_64. Inside an AppImage the privileged worker is started from the AppImage file itself.
- Desktop entry and 128 px icon, `packaging/build-deb.sh`, and RPM metadata in `Cargo.toml`.

### Previews: macOS and Windows (experimental)
Both are attached to the 0.1.0 release as previews. They build and their automated tests pass,
but **neither has been tried with real drives yet**: test with a spare USB stick and keep backups.

**macOS** (`OxiBoot-0.1.0-macos.dmg` and `.zip`, macOS 13 or later)
- A native **SwiftUI** app on the shared **Rust** core, linked through a small **C** interface
  (`oxiboot.h`). Universal binary for Apple Silicon and Intel.
- Drive discovery through `diskutil`; raw sector-aligned writes to `/dev/rdiskN`; unmount and eject
  through `diskutil`; the system password dialog (via `osascript`) for administrator rights.
- Formats FAT32 and exFAT (macOS cannot create NTFS, ext or Btrfs).
- Mac features: standard title bar buttons, menu bar commands with shortcuts, a Preferences window
  (Cmd+,), drag and drop of an image onto the window, file picker, progress percentage in the Dock
  icon, a notification and Dock bounce when a job ends, and sleep prevention while writing.
- Ad-hoc signed, not notarized: the first time, right-click the app and choose Open.
- Built and tested on GitHub's macOS machines (the Rust tests run natively on a Mac).

**Windows** (`oxiboot-0.1.0-windows-x86_64.zip`, Windows 10 and 11, x86-64)
- The same egui app as on Linux with a Windows backend: drive discovery through PowerShell
  (`Get-Disk`), a UAC prompt for administrator rights, sector-aligned raw writes to
  `\\.\PhysicalDriveN` after the disk's volumes are cleared.
- Formats FAT32, exFAT and NTFS through PowerShell (`Format-Volume`).
- Portable `oxiboot.exe` with the application icon embedded. Not code-signed, so SmartScreen warns.
- Checked by running it under Wine; real disk operations are untested.

**Shared**
- The Rust code is now a core library (drives, images, the privileged worker, checksums, the
  translations and the C interface) plus the egui front-end.
- Always uses the dark theme, even when the operating system is set to a light theme.
- liblzma is bundled, so the Linux packages no longer depend on the system library.

### Known limitations
- The Linux version is the tested one. The macOS and Windows previews are experimental (see above).
- Not included: Windows ISO extraction and WIM handling, Windows To Go, Windows 11 setup
  options, UEFI:NTFS, DOS and FreeDOS, Syslinux and GRUB installation for non-hybrid ISOs,
  VHD and FFU images, persistent partitions, SMART data, ISO download and update checks.
- Progress and error messages from the disk-writing worker are not translated yet.
- Right-to-left languages (such as Arabic and Hebrew) are not supported.
- Packages are x86_64 only (the macOS app is universal), and the `.rpm` has not been test-installed.
- The macOS and Windows previews cannot format ext2/3/4 or Btrfs; Windows also cannot format FAT32
  on drives over 32 GB.

### Changed (during development, before release)
- Settled on the name **OxiBoot**. The package, binary, launcher, icon, config folder and
  environment variables use `oxiboot` / `OXIBOOT_*`.
- Replaced the first blue interface with the navy and orange design.
- Replaced the pill outline and the glow behind the buttons with a flatter look.
- The tagline under the title shrinks to fit longer translations.

### Developer notes
- Rust 2024 edition, `eframe`/`egui` 0.38. Build with `cargo build --release`, test with
  `cargo test`, package with `packaging/build-deb.sh`.
- macOS: `macos/build-app.sh` builds the universal Rust library, the SwiftUI app and the `.dmg`
  (needs a Mac with Xcode; GitHub Actions runs it from `.github/workflows/macos.yml`).
- `OXIBOOT_SHOT=/path.png` saves one frame of the window and exits (used for screenshots).
- `OXIBOOT_SHOW_SETTINGS=1` opens the Settings window at start (also in the macOS app, together
  with `OXIBOOT_SHOW_INTERNAL=1` to list internal drives).
- `OXIBOOT_TEST_ALLOW_FILE=1` lets the worker write to a regular file, for tests.

[0.1.0]: https://github.com/fabox-os/OxiBoot/releases/tag/v0.1.0
