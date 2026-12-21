# Changelog

All notable changes to Tuxus Boot are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/).

## [0.1.0] - 2026-12-21

First public release.

### About

Tuxus Boot creates bootable USB drives on Linux. It began as **Rufus for Linux** (crate `rufus-rs`),
a Rust port of the core of [Rufus](https://github.com/pbatard/rufus), and was renamed **Tuxus Boot**
before release. It is a separate application and is not affiliated with the Rufus project.
Licensed GPL-3.0. Linux only (x86_64 packages).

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
- The interface runs unprivileged. Disk work runs in a separate `tuxus-boot --worker` process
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
  The choice is saved to `~/.config/tuxus-boot/language`.
- Noto Sans is used when installed, with a system font fallback for Chinese, Japanese and Korean.

**Packaging**
- `.deb` (Debian, Ubuntu), `.rpm` (Fedora, openSUSE), an `.AppImage` and a `.tar.gz` for any distro,
  all x86_64. Inside an AppImage the privileged worker is started from the AppImage file itself.
- Desktop entry and 128 px icon, `packaging/build-deb.sh`, and RPM metadata in `Cargo.toml`.

### Known limitations
- Linux only. Windows and macOS are not supported, because drive detection and writing depend on
  Linux block devices, `sysfs` and `pkexec`.
- Not included from Rufus: Windows ISO extraction and WIM handling, Windows To Go, Windows 11 setup
  options, UEFI:NTFS, DOS and FreeDOS, Syslinux and GRUB installation for non-hybrid ISOs,
  VHD and FFU images, persistent partitions, SMART data, ISO download and update checks.
- Progress and error messages from the disk-writing worker are not translated yet.
- Right-to-left languages (such as Arabic and Hebrew) are not supported.
- Packages are x86_64 only, and the `.rpm` has not been test-installed.

### Changed (during development, before release)
- Renamed from "Rufus for Linux" to "RustBoot", then to **Tuxus Boot**. The package, binary,
  launcher, icon, config folder and environment variables use `tuxus-boot` / `TUXUS_BOOT_*`.
- Replaced the first "steel and ice" blue interface with the navy and orange design.
- Replaced the pill outline and the glow behind the buttons with a flatter look.
- The tagline under the title shrinks to fit longer translations.

### Developer notes
- Rust 2024 edition, `eframe`/`egui` 0.38. Build with `cargo build --release`, test with
  `cargo test`, package with `packaging/build-deb.sh`.
- `TUXUS_BOOT_SHOT=/path.png` saves one frame of the window and exits (used for screenshots).
- `TUXUS_BOOT_SHOW_SETTINGS=1` opens the Settings window at start.
- `TUXUS_BOOT_TEST_ALLOW_FILE=1` lets the worker write to a regular file, for tests.

[0.1.0]: https://github.com/fabox-os/Tuxus-Boot/releases/tag/v0.1.0
