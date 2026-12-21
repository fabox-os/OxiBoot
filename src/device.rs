//! Block device discovery through sysfs (replaces the Win32 SetupAPI/IOCTL
//! enumeration in the original `dev.c` / `drive.c`).

#[cfg(target_os = "linux")]
use std::fs;
#[cfg(target_os = "linux")]
use std::path::Path;

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Device {
    /// Kernel name, e.g. `sdb`.
    pub name: String,
    pub path: String,
    pub vendor: String,
    pub model: String,
    pub size: u64,
    pub removable: bool,
    pub usb: bool,
    /// True if this disk (or a partition/holder of it) backs a system mount point.
    pub system: bool,
    pub mounts: Vec<String>,
}

impl Device {
    pub fn label(&self) -> String {
        let id = format!("{} {}", self.vendor, self.model).trim().to_string();
        let id = if id.is_empty() { "Unknown device".to_string() } else { id };
        format!("{} [{}] ({})", id, human_size(self.size), self.path)
    }
}

pub fn human_size(b: u64) -> String {
    const U: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{} B", b)
    } else {
        format!("{:.1} {}", v, U[i])
    }
}

#[cfg(target_os = "linux")]
fn read_trim(p: impl AsRef<Path>) -> String {
    fs::read_to_string(p).unwrap_or_default().trim().to_string()
}

/// One entry of /proc/self/mountinfo: (source device node, mount point).
#[cfg(target_os = "linux")]
pub fn parse_mountinfo(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        // fields: id parent maj:min root mountpoint opts [optional...] - fstype source superopts
        let Some((pre, post)) = line.split_once(" - ") else { continue };
        let pre: Vec<&str> = pre.split(' ').collect();
        let post: Vec<&str> = post.split(' ').collect();
        if pre.len() < 5 || post.len() < 2 {
            continue;
        }
        out.push((unescape(post[1]), unescape(pre[4])));
    }
    out
}

#[cfg(target_os = "linux")]
fn unescape(s: &str) -> String {
    // mountinfo escapes space/tab/newline/backslash as \040 \011 \012 \134
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 3 < b.len() + 0 && b[i + 1..i + 4].iter().all(|c| c.is_ascii_digit()) {
            let v = (b[i + 1] - b'0') as u32 * 64 + (b[i + 2] - b'0') as u32 * 8 + (b[i + 3] - b'0') as u32;
            out.push(v as u8);
            i += 4;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Names of all block devices that are partitions of / stacked on `disk`
/// (e.g. `sdb1`, and device-mapper holders).
#[cfg(target_os = "linux")]
fn related_nodes(disk: &str) -> Vec<String> {
    let mut v = vec![disk.to_string()];
    if let Ok(rd) = fs::read_dir(format!("/sys/block/{disk}")) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n.starts_with(disk) && e.path().join("partition").exists() {
                v.push(n.clone());
                if let Ok(h) = fs::read_dir(e.path().join("holders")) {
                    for hh in h.flatten() {
                        v.push(hh.file_name().to_string_lossy().into_owned());
                    }
                }
            }
        }
    }
    if let Ok(h) = fs::read_dir(format!("/sys/block/{disk}/holders")) {
        for hh in h.flatten() {
            v.push(hh.file_name().to_string_lossy().into_owned());
        }
    }
    v
}

#[cfg(target_os = "linux")]
fn node_of(src: &str) -> Option<String> {
    // Resolve /dev/disk/by-* and /dev/mapper symlinks to a kernel name.
    let p = fs::canonicalize(src).ok()?;
    Some(p.file_name()?.to_string_lossy().into_owned())
}

/// Mount points belonging to `disk` or any of its partitions.
#[cfg(target_os = "linux")]
pub fn mounts_of(disk: &str, mountinfo: &[(String, String)]) -> Vec<String> {
    let nodes = related_nodes(disk);
    let mut out = Vec::new();
    for (src, mp) in mountinfo {
        if !src.starts_with("/dev/") {
            continue;
        }
        if let Some(n) = node_of(src) {
            if nodes.contains(&n) {
                out.push(mp.clone());
            }
        }
    }
    out
}

#[cfg(target_os = "linux")]
const SYSTEM_MOUNTS: &[&str] = &["/", "/boot", "/boot/efi", "/usr", "/var", "/home", "/etc", "/opt", "[SWAP]"];

#[cfg(target_os = "linux")]
fn swap_nodes() -> Vec<String> {
    fs::read_to_string("/proc/swaps")
        .unwrap_or_default()
        .lines()
        .skip(1)
        .filter_map(|l| l.split_whitespace().next())
        .filter_map(node_of)
        .collect()
}

#[cfg(target_os = "linux")]
pub fn enumerate(include_all: bool) -> Vec<Device> {
    let mi = parse_mountinfo(&fs::read_to_string("/proc/self/mountinfo").unwrap_or_default());
    let swaps = swap_nodes();
    let mut devs = Vec::new();
    let Ok(rd) = fs::read_dir("/sys/block") else { return devs };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if ["loop", "ram", "zram", "dm-", "md", "sr", "fd", "nbd"].iter().any(|p| name.starts_with(p)) {
            continue;
        }
        let base = e.path();
        let sectors: u64 = read_trim(base.join("size")).parse().unwrap_or(0);
        if sectors == 0 {
            continue; // empty card-reader slot
        }
        let removable = read_trim(base.join("removable")) == "1";
        let real = fs::canonicalize(base.join("device")).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        let usb = real.contains("/usb");
        let mounts = mounts_of(&name, &mi);
        let rel = related_nodes(&name);
        let system = mounts.iter().any(|m| SYSTEM_MOUNTS.contains(&m.as_str())) || swaps.iter().any(|s| rel.contains(s));
        if !include_all && !(usb || removable) {
            continue;
        }
        devs.push(Device {
            path: format!("/dev/{name}"),
            vendor: read_trim(base.join("device/vendor")),
            model: read_trim(base.join("device/model")),
            size: sectors * 512,
            removable,
            usb,
            system,
            mounts,
            name,
        });
    }
    devs.sort_by(|a, b| a.path.cmp(&b.path));
    devs
}

/// Independent re-check used by the privileged worker before touching a device.
#[cfg(target_os = "linux")]
pub fn validate_target(path: &str) -> Result<Device, String> {
    let name = path.strip_prefix("/dev/").ok_or("device must be under /dev")?;
    if name.contains('/') || name.contains("..") || name.is_empty() {
        return Err("invalid device name".into());
    }
    enumerate(true)
        .into_iter()
        .find(|d| d.name == name)
        .ok_or_else(|| format!("{path} is not a whole-disk block device"))
        .and_then(|d| {
            if d.system {
                Err(format!("refusing to modify {path}: it holds a system mount or swap"))
            } else {
                Ok(d)
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn mountinfo_parses_and_unescapes() {
        let t = "36 35 98:0 / /mnt/my\\040usb rw,noatime master:1 - vfat /dev/sdb1 rw\n\
                 20 1 8:2 / / rw - ext4 /dev/sda2 rw\n";
        let m = parse_mountinfo(t);
        assert_eq!(m[0], ("/dev/sdb1".to_string(), "/mnt/my usb".to_string()));
        assert_eq!(m[1], ("/dev/sda2".to_string(), "/".to_string()));
    }

    #[test]
    fn human_sizes() {
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(16 * 1024 * 1024 * 1024), "16.0 GB");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn validate_rejects_bad_paths() {
        assert!(validate_target("/etc/passwd").is_err());
        assert!(validate_target("/dev/../etc/passwd").is_err());
        assert!(validate_target("/dev/nonexistent0").is_err());
    }
}

#[cfg(windows)]
pub use crate::device_win::{enumerate, validate_target};
#[cfg(target_os = "macos")]
pub use crate::device_mac::{enumerate, validate_target};

/// Other systems have no drive backend yet: nothing is listed and nothing can be written.
#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
pub fn enumerate(_include_all: bool) -> Vec<Device> {
    Vec::new()
}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
pub fn validate_target(path: &str) -> Result<Device, String> {
    Err(format!("{path}: drive access is not supported on this system"))
}
