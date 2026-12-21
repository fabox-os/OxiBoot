//! Windows drive discovery. Disks are listed through PowerShell's storage cmdlets
//! (`Get-Disk` / `Get-Partition`), which avoids hand-written DeviceIoControl code.
//! Physical drives are addressed as `\\.\PhysicalDriveN`.

use crate::device::Device;
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(untagged)]
enum OneOrMany<T> {
    Many(Vec<T>),
    One(T),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Letters {
    Many(Vec<String>),
    One(String),
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Disk {
    number: u32,
    name: Option<String>,
    size: Option<u64>,
    bus_type: Option<String>,
    is_system: Option<bool>,
    is_boot: Option<bool>,
    letters: Option<Letters>,
}

/// PowerShell that prints every disk as JSON.
const LIST_SCRIPT: &str = r#"$ErrorActionPreference='SilentlyContinue'
Get-Disk | ForEach-Object {
  $d = $_
  $l = @(Get-Partition -DiskNumber $d.Number | Where-Object { $_.DriveLetter } | ForEach-Object { "$($_.DriveLetter):" })
  [pscustomobject]@{ Number=[int]$d.Number; Name=$d.FriendlyName; Size=[uint64]$d.Size; BusType=[string]$d.BusType; IsSystem=[bool]$d.IsSystem; IsBoot=[bool]$d.IsBoot; Letters=$l }
} | ConvertTo-Json -Compress -Depth 3"#;

/// Runs a PowerShell script without showing a console window and returns its stdout.
#[cfg(windows)]
pub fn powershell(script: &str) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .output()
        .map_err(|e| format!("cannot run PowerShell: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(not(windows))]
pub fn powershell(_script: &str) -> Result<String, String> {
    Err("PowerShell is only available on Windows".into())
}

/// Turns the JSON printed by `LIST_SCRIPT` into devices. `system_drive` is e.g. `C:`.
pub fn parse_disks(json: &str, system_drive: &str) -> Vec<Device> {
    let json = json.trim().trim_start_matches('\u{feff}');
    if json.is_empty() {
        return vec![];
    }
    let disks: Vec<Disk> = match serde_json::from_str::<OneOrMany<Disk>>(json) {
        Ok(OneOrMany::Many(v)) => v,
        Ok(OneOrMany::One(d)) => vec![d],
        Err(_) => return vec![],
    };
    let mut out = Vec::new();
    for d in disks {
        let size = d.size.unwrap_or(0);
        if size == 0 {
            continue; // empty card-reader slot
        }
        let bus = d.bus_type.clone().unwrap_or_default();
        let usb = bus.eq_ignore_ascii_case("usb");
        let removable = usb || ["sd", "mmc"].iter().any(|b| bus.eq_ignore_ascii_case(b));
        let mounts: Vec<String> = match d.letters {
            Some(Letters::Many(v)) => v,
            Some(Letters::One(s)) => vec![s],
            None => vec![],
        };
        let system = d.is_system.unwrap_or(false)
            || d.is_boot.unwrap_or(false)
            || mounts.iter().any(|m| m.eq_ignore_ascii_case(system_drive));
        out.push(Device {
            name: format!("PhysicalDrive{}", d.number),
            path: format!(r"\\.\PhysicalDrive{}", d.number),
            vendor: String::new(),
            model: d.name.unwrap_or_default().trim().to_string(),
            size,
            removable,
            usb,
            system,
            mounts,
        });
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

pub fn enumerate(include_all: bool) -> Vec<Device> {
    let sys = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let json = powershell(LIST_SCRIPT).unwrap_or_default();
    parse_disks(&json, &sys).into_iter().filter(|d| include_all || d.usb || d.removable).collect()
}

/// Drive number of `\\.\PhysicalDriveN`, if `path` has exactly that form.
pub fn physical_number(path: &str) -> Option<u32> {
    let rest = path.strip_prefix(r"\\.\PhysicalDrive")?;
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    rest.parse().ok()
}

/// Independent re-check used by the privileged worker before touching a device.
pub fn validate_target(path: &str) -> Result<Device, String> {
    let n = physical_number(path).ok_or("device must be of the form \\\\.\\PhysicalDriveN")?;
    let name = format!("PhysicalDrive{n}");
    enumerate(true)
        .into_iter()
        .find(|d| d.name == name)
        .ok_or_else(|| format!("{path} is not a disk"))
        .and_then(|d| {
            if d.system {
                Err(format!("refusing to modify {path}: it is a system or boot disk"))
            } else {
                Ok(d)
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_array_and_flags_system_disk() {
        let j = r#"[{"Number":0,"Name":"Samsung SSD","Size":512110190592,"BusType":"NVMe","IsSystem":true,"IsBoot":true,"Letters":["C:"]},
                    {"Number":1,"Name":"USB DISK 3.0","Size":62008590336,"BusType":"USB","IsSystem":false,"IsBoot":false,"Letters":["E:"]}]"#;
        let d = parse_disks(j, "C:");
        assert_eq!(d.len(), 2);
        assert!(d[0].system && !d[0].usb);
        assert_eq!(d[1].path, r"\\.\PhysicalDrive1");
        assert!(d[1].usb && d[1].removable && !d[1].system);
        assert_eq!(d[1].mounts, vec!["E:"]);
    }

    #[test]
    fn parses_single_object_and_string_letter() {
        let j = r#"{"Number":2,"Name":"Card","Size":32000000000,"BusType":"SD","IsSystem":false,"IsBoot":false,"Letters":"F:"}"#;
        let d = parse_disks(j, "C:");
        assert_eq!(d.len(), 1);
        assert!(d[0].removable && !d[0].usb);
        assert_eq!(d[0].mounts, vec!["F:"]);
    }

    #[test]
    fn empty_and_zero_size_are_ignored() {
        assert!(parse_disks("", "C:").is_empty());
        let j = r#"{"Number":3,"Name":"Empty slot","Size":0,"BusType":"USB","Letters":[]}"#;
        assert!(parse_disks(j, "C:").is_empty());
    }

    #[test]
    fn system_drive_letter_marks_system() {
        let j = r#"{"Number":4,"Name":"Odd","Size":1000000000,"BusType":"SATA","IsSystem":false,"IsBoot":false,"Letters":["c:"]}"#;
        assert!(parse_disks(j, "C:")[0].system);
    }

    #[test]
    fn physical_drive_paths_are_strict() {
        assert_eq!(physical_number(r"\\.\PhysicalDrive7"), Some(7));
        assert_eq!(physical_number(r"\\.\PhysicalDrive"), None);
        assert_eq!(physical_number(r"\\.\PhysicalDrive1;calc"), None);
        assert_eq!(physical_number("/dev/sdb"), None);
    }
}
