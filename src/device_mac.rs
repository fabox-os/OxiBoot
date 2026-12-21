//! macOS drive discovery through `diskutil` (its `-plist` output is stable and machine readable).
//! Disks are addressed as `/dev/diskN`; raw writes go to `/dev/rdiskN`.

use crate::device::Device;
use plist::Value;
use std::collections::{HashMap, HashSet};

fn parse(xml: &[u8]) -> Option<Value> {
    Value::from_reader(std::io::Cursor::new(xml)).ok()
}

/// `disk0s2` -> `disk0`.
pub fn whole_of(id: &str) -> String {
    match id.strip_prefix("disk") {
        Some(rest) => {
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            format!("disk{digits}")
        }
        None => id.to_string(),
    }
}

/// Whole-disk identifiers from `diskutil list -plist`.
pub fn whole_disks(list_xml: &[u8]) -> Vec<String> {
    let Some(v) = parse(list_xml) else { return vec![] };
    v.as_dictionary()
        .and_then(|d| d.get("WholeDisks"))
        .and_then(|a| a.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_string().map(String::from)).collect())
        .unwrap_or_default()
}

/// Mount points per whole disk, from the partition lists in `diskutil list -plist`.
pub fn mounts_by_disk(list_xml: &[u8]) -> HashMap<String, Vec<String>> {
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    let Some(v) = parse(list_xml) else { return out };
    let Some(entries) = v.as_dictionary().and_then(|d| d.get("AllDisksAndPartitions")).and_then(|a| a.as_array()) else {
        return out;
    };
    for e in entries {
        let Some(d) = e.as_dictionary() else { continue };
        let Some(id) = d.get("DeviceIdentifier").and_then(|x| x.as_string()) else { continue };
        for key in ["Partitions", "APFSVolumes"] {
            if let Some(parts) = d.get(key).and_then(|x| x.as_array()) {
                for p in parts {
                    if let Some(mp) = p.as_dictionary().and_then(|p| p.get("MountPoint")).and_then(|m| m.as_string()) {
                        if !mp.is_empty() {
                            out.entry(id.to_string()).or_default().push(mp.to_string());
                        }
                    }
                }
            }
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct Info {
    pub id: String,
    pub size: u64,
    pub internal: bool,
    pub removable: bool,
    pub usb: bool,
    pub virtual_disk: bool,
    pub whole: bool,
    pub model: String,
}

/// Fields of interest from `diskutil info -plist <disk>`.
pub fn parse_info(xml: &[u8]) -> Option<Info> {
    let v = parse(xml)?;
    let d = v.as_dictionary()?;
    let s = |k: &str| d.get(k).and_then(|x| x.as_string()).unwrap_or("").to_string();
    let b = |k: &str| d.get(k).and_then(|x| x.as_boolean()).unwrap_or(false);
    let size = d
        .get("TotalSize")
        .or_else(|| d.get("Size"))
        .and_then(|x| x.as_unsigned_integer().or_else(|| x.as_signed_integer().map(|i| i.max(0) as u64)))
        .unwrap_or(0);
    let model = {
        let m = s("MediaName");
        if m.is_empty() { s("IORegistryEntryName") } else { m }
    };
    let bus = s("BusProtocol");
    let virt = s("VirtualOrPhysical").eq_ignore_ascii_case("virtual") || b("SystemImage") || bus.eq_ignore_ascii_case("Disk Image");
    Some(Info {
        id: s("DeviceIdentifier"),
        size,
        internal: b("Internal"),
        removable: b("Removable") || b("RemovableMedia") || b("Ejectable") || b("RemovableMediaOrExternalDevice"),
        usb: bus.eq_ignore_ascii_case("USB"),
        virtual_disk: virt,
        whole: d.get("WholeDisk").and_then(|x| x.as_boolean()).unwrap_or(true),
        model: model.trim().to_string(),
    })
}

/// Whole disks that hold the running system: the parent of `/` and the physical stores
/// behind an APFS container (from `diskutil info -plist /`).
pub fn boot_disks(root_info_xml: &[u8]) -> HashSet<String> {
    let mut set = HashSet::new();
    let Some(v) = parse(root_info_xml) else { return set };
    let Some(d) = v.as_dictionary() else { return set };
    if let Some(p) = d.get("ParentWholeDisk").and_then(|x| x.as_string()) {
        set.insert(p.to_string());
    }
    if let Some(a) = d.get("APFSPhysicalStores").and_then(|x| x.as_array()) {
        for st in a {
            if let Some(id) = st.as_dictionary().and_then(|s| s.get("APFSPhysicalStore")).and_then(|x| x.as_string()) {
                set.insert(whole_of(id));
            }
        }
    }
    set
}

/// Builds the device list from the raw `diskutil` outputs. Internal disks are always
/// marked as system disks (locked); they only show up when `include_all` is set.
pub fn assemble(list_xml: &[u8], infos: &[Vec<u8>], root_info_xml: &[u8], include_all: bool) -> Vec<Device> {
    let mounts = mounts_by_disk(list_xml);
    let boot = boot_disks(root_info_xml);
    let mut out = Vec::new();
    for xml in infos {
        let Some(i) = parse_info(xml) else { continue };
        if !i.whole || i.virtual_disk || i.size == 0 || !i.id.starts_with("disk") {
            continue;
        }
        if !include_all && i.internal {
            continue;
        }
        out.push(Device {
            name: i.id.clone(),
            path: format!("/dev/{}", i.id),
            vendor: String::new(),
            model: i.model,
            size: i.size,
            removable: i.removable || !i.internal,
            usb: i.usb,
            system: i.internal || boot.contains(&i.id),
            mounts: mounts.get(&i.id).cloned().unwrap_or_default(),
        });
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

#[cfg(target_os = "macos")]
fn diskutil(args: &[&str]) -> Vec<u8> {
    std::process::Command::new("/usr/sbin/diskutil").args(args).output().map(|o| o.stdout).unwrap_or_default()
}

#[cfg(target_os = "macos")]
pub fn enumerate(include_all: bool) -> Vec<Device> {
    let list = diskutil(&["list", "-plist"]);
    let infos: Vec<Vec<u8>> = whole_disks(&list).iter().map(|d| diskutil(&["info", "-plist", d])).collect();
    let root = diskutil(&["info", "-plist", "/"]);
    assemble(&list, &infos, &root, include_all)
}

/// `/dev/diskN` or `/dev/rdiskN` -> `diskN`, rejecting anything else.
pub fn disk_name(path: &str) -> Option<String> {
    let name = path.strip_prefix("/dev/")?;
    let name = name.strip_prefix('r').unwrap_or(name);
    let digits = name.strip_prefix("disk")?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(name.to_string())
}

/// Independent re-check used by the privileged worker before touching a device.
#[cfg(target_os = "macos")]
pub fn validate_target(path: &str) -> Result<Device, String> {
    let name = disk_name(path).ok_or("device must be of the form /dev/diskN")?;
    enumerate(true)
        .into_iter()
        .find(|d| d.name == name)
        .ok_or_else(|| format!("{path} is not a whole disk"))
        .and_then(|d| {
            if d.system {
                Err(format!("refusing to modify {path}: it is an internal or boot disk"))
            } else {
                Ok(d)
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plist_of(body: &str) -> Vec<u8> {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\"><plist version=\"1.0\"><dict>{body}</dict></plist>"
        )
        .into_bytes()
    }

    const LIST: &str = r#"<key>AllDisksAndPartitions</key><array>
        <dict><key>DeviceIdentifier</key><string>disk0</string><key>Partitions</key><array>
            <dict><key>DeviceIdentifier</key><string>disk0s1</string></dict></array></dict>
        <dict><key>DeviceIdentifier</key><string>disk3</string><key>APFSVolumes</key><array>
            <dict><key>DeviceIdentifier</key><string>disk3s1</string><key>MountPoint</key><string>/</string></dict></array></dict>
        <dict><key>DeviceIdentifier</key><string>disk4</string><key>Partitions</key><array>
            <dict><key>DeviceIdentifier</key><string>disk4s1</string><key>MountPoint</key><string>/Volumes/USB STICK</string></dict></array></dict>
        </array><key>WholeDisks</key><array><string>disk0</string><string>disk3</string><string>disk4</string></array>"#;

    fn info(id: &str, internal: bool, bus: &str, virt: &str, size: u64, name: &str) -> Vec<u8> {
        plist_of(&format!(
            "<key>DeviceIdentifier</key><string>{id}</string><key>Internal</key><{internal}/><key>BusProtocol</key><string>{bus}</string>\
             <key>VirtualOrPhysical</key><string>{virt}</string><key>TotalSize</key><integer>{size}</integer><key>MediaName</key><string>{name}</string>\
             <key>WholeDisk</key><true/><key>Ejectable</key><{}/>",
            !internal
        ))
    }

    #[test]
    fn lists_disks_and_mounts() {
        let l = plist_of(LIST);
        assert_eq!(whole_disks(&l), vec!["disk0", "disk3", "disk4"]);
        let m = mounts_by_disk(&l);
        assert_eq!(m["disk4"], vec!["/Volumes/USB STICK"]);
        assert_eq!(m["disk3"], vec!["/"]);
    }

    #[test]
    fn internal_and_boot_disks_are_system_and_images_are_skipped() {
        let l = plist_of(LIST);
        let infos = vec![
            info("disk0", true, "Apple Fabric", "Physical", 500_000_000_000, "APPLE SSD"),
            info("disk3", true, "Apple Fabric", "Virtual", 494_000_000_000, "APFS Container"),
            info("disk4", false, "USB", "Physical", 62_000_000_000, "SanDisk Ultra"),
        ];
        let root = plist_of("<key>ParentWholeDisk</key><string>disk3</string><key>APFSPhysicalStores</key><array><dict><key>APFSPhysicalStore</key><string>disk0s2</string></dict></array>");
        let all = assemble(&l, &infos, &root, true);
        assert_eq!(all.len(), 2, "virtual APFS container is skipped");
        assert!(all[0].system && all[0].name == "disk0");
        let usb = &all[1];
        assert_eq!((usb.path.as_str(), usb.usb, usb.removable, usb.system), ("/dev/disk4", true, true, false));
        assert_eq!(usb.mounts, vec!["/Volumes/USB STICK"]);
        assert_eq!(usb.model, "SanDisk Ultra");
        let ext = assemble(&l, &infos, &root, false);
        assert_eq!(ext.len(), 1);
        assert_eq!(ext[0].name, "disk4");
    }

    #[test]
    fn an_external_boot_disk_is_locked() {
        let l = plist_of(LIST);
        let infos = vec![info("disk4", false, "USB", "Physical", 62_000_000_000, "Boot stick")];
        let root = plist_of("<key>ParentWholeDisk</key><string>disk4</string>");
        assert!(assemble(&l, &infos, &root, false)[0].system);
    }

    #[test]
    fn disk_names_are_strict() {
        assert_eq!(disk_name("/dev/disk4").as_deref(), Some("disk4"));
        assert_eq!(disk_name("/dev/rdisk12").as_deref(), Some("disk12"));
        assert_eq!(disk_name("/dev/disk4s1"), None);
        assert_eq!(disk_name("/dev/disk"), None);
        assert_eq!(disk_name("/dev/disk4;rm"), None);
        assert_eq!(disk_name("/etc/passwd"), None);
        assert_eq!(whole_of("disk0s2"), "disk0");
        assert_eq!(whole_of("disk12"), "disk12");
    }

    #[test]
    fn garbage_is_ignored() {
        assert!(whole_disks(b"nope").is_empty());
        assert!(assemble(b"x", &[b"y".to_vec()], b"z", true).is_empty());
    }
}
