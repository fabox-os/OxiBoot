//! Messages exchanged between the unprivileged GUI and the privileged worker.
//! The GUI sends one `Job` as a JSON line on the worker's stdin (later lines
//! containing `cancel` abort it); the worker answers with `Event` JSON lines
//! on stdout.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PartScheme {
    Mbr,
    Gpt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FsType {
    Fat32,
    ExFat,
    Ntfs,
    Ext2,
    Ext3,
    Ext4,
    Btrfs,
}

impl FsType {
    pub const ALL: [FsType; 7] = [
        FsType::Fat32,
        FsType::ExFat,
        FsType::Ntfs,
        FsType::Ext2,
        FsType::Ext3,
        FsType::Ext4,
        FsType::Btrfs,
    ];
    /// File systems this build can create (Windows: FAT32, exFAT, NTFS; macOS: FAT32, exFAT).
    pub fn supported(self) -> bool {
        if cfg!(windows) {
            matches!(self, FsType::Fat32 | FsType::ExFat | FsType::Ntfs)
        } else if cfg!(target_os = "macos") {
            matches!(self, FsType::Fat32 | FsType::ExFat)
        } else {
            true
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            FsType::Fat32 => "FAT32",
            FsType::ExFat => "exFAT",
            FsType::Ntfs => "NTFS",
            FsType::Ext2 => "ext2",
            FsType::Ext3 => "ext3",
            FsType::Ext4 => "ext4",
            FsType::Btrfs => "btrfs",
        }
    }
}

/// Firmware the drive should boot on (Rufus "Target system").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Target {
    Bios,
    Uefi,
    BiosUefi,
}

impl Target {
    pub const ALL: [Target; 3] = [Target::Bios, Target::Uefi, Target::BiosUefi];
    pub fn name(self) -> &'static str {
        match self {
            Target::Bios => "BIOS (or UEFI-CSM)",
            Target::Uefi => "UEFI (non CSM)",
            Target::BiosUefi => "BIOS or UEFI",
        }
    }
    pub fn has_bios(self) -> bool {
        matches!(self, Target::Bios | Target::BiosUefi)
    }
    pub fn has_uefi(self) -> bool {
        matches!(self, Target::Uefi | Target::BiosUefi)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Job {
    /// Write an (optionally compressed) disk image byte-for-byte (Rufus "DD Image" mode).
    WriteImage {
        device: String,
        image: String,
        verify: bool,
        /// Power the drive off (udisks) once the write has finished.
        eject: bool,
    },
    /// Create a partition table with a single partition and format it.
    Format {
        device: String,
        scheme: PartScheme,
        fs: FsType,
        label: String,
        quick: bool,
        target: Target,
        /// Cluster size in bytes; 0 selects the file system default.
        cluster: u32,
    },
    /// Destructive read/write pattern test of the whole device.
    BadBlocks { device: String, passes: u32 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Event {
    Log(String),
    Status(String),
    /// Progress in bytes: (done, total).
    Progress(u64, u64),
    Done(String),
    Failed(String),
    Cancelled,
}
