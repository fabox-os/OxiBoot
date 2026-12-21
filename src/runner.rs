//! GUI-side process management: launches the privileged worker (via `pkexec` when
//! not already root) and forwards its events to the UI thread.

use crate::job::{Event, Job};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};

pub struct Running {
    pub rx: Receiver<Event>,
    stdin: Option<ChildStdin>,
    /// Windows/macOS elevated worker: creating this file cancels the job.
    cancel_file: Option<std::path::PathBuf>,
}

/// A cheap handle that can stop a job from another thread.
#[derive(Clone)]
pub struct Canceller {
    stdin: std::sync::Arc<std::sync::Mutex<Option<ChildStdin>>>,
    file: Option<std::path::PathBuf>,
}

impl Canceller {
    pub fn cancel(&self) {
        if let Some(s) = self.stdin.lock().unwrap().as_mut() {
            let _ = writeln!(s, "cancel");
            let _ = s.flush();
        }
        if let Some(p) = &self.file {
            let _ = std::fs::write(p, b"cancel");
        }
    }
}

impl Running {
    /// Moves the cancel channel into a handle that other threads can hold.
    pub fn canceller(&mut self) -> Canceller {
        Canceller { stdin: std::sync::Arc::new(std::sync::Mutex::new(self.stdin.take())), file: self.cancel_file.clone() }
    }

    pub fn cancel(&mut self) {
        if let Some(s) = self.stdin.as_mut() {
            let _ = writeln!(s, "cancel");
            let _ = s.flush();
        }
        if let Some(p) = &self.cancel_file {
            let _ = std::fs::write(p, b"cancel");
        }
    }
}

#[cfg(unix)]
pub fn is_root() -> bool {
    // SAFETY: geteuid has no preconditions.
    unsafe { libc::geteuid() == 0 }
}


/// True when the process already has administrator rights.
#[cfg(windows)]
pub fn is_root() -> bool {
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn IsUserAnAdmin() -> i32;
    }
    // SAFETY: IsUserAnAdmin takes no arguments and has no preconditions.
    unsafe { IsUserAnAdmin() != 0 }
}

#[cfg(not(any(unix, windows)))]
pub fn is_root() -> bool {
    false
}

fn spawn_worker() -> Result<Child, String> {
    // Inside an AppImage the binary lives on a FUSE mount that root cannot read, so the
    // privileged worker is started from the AppImage file itself.
    let exe = match std::env::var_os("APPIMAGE").map(std::path::PathBuf::from).filter(|p| p.is_file()) {
        Some(p) => p,
        None => std::env::current_exe().map_err(|e| format!("cannot locate executable: {e}"))?,
    };
    let mut cmd = if is_root() {
        let mut c = Command::new(&exe);
        c.arg("--worker");
        c
    } else {
        let mut c = Command::new("pkexec");
        c.arg(&exe).arg("--worker");
        c
    };
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    cmd.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "pkexec (polkit) is required to get the privileges needed to write to drives".to_string()
        } else {
            format!("cannot start worker: {e}")
        }
    })
}

/// Called from worker threads whenever new events are waiting (to wake the UI).
pub type Wake = std::sync::Arc<dyn Fn() + Send + Sync>;

pub fn start(job: &Job, wake: Wake) -> Result<Running, String> {
    #[cfg(any(windows, target_os = "macos"))]
    if !is_root() {
        return start_elevated(job, wake);
    }
    let mut child = spawn_worker()?;
    let mut stdin = child.stdin.take().unwrap();
    let line = serde_json::to_string(job).map_err(|e| e.to_string())?;
    writeln!(stdin, "{line}").map_err(|e| e.to_string())?;
    stdin.flush().map_err(|e| e.to_string())?;
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut terminal = false;
        for l in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Ok(e) = serde_json::from_str::<Event>(&l) {
                terminal |= matches!(e, Event::Done(_) | Event::Failed(_) | Event::Cancelled);
                let _ = tx.send(e);
                wake();
            }
        }
        let status = child.wait();
        if !terminal {
            let msg = match status {
                Ok(s) if s.code() == Some(126) || s.code() == Some(127) => {
                    "Authentication was cancelled or denied".to_string()
                }
                Ok(s) => format!("Worker exited unexpectedly ({s})"),
                Err(e) => format!("Worker error: {e}"),
            };
            let _ = tx.send(Event::Failed(msg));
        }
        wake();
    });
    Ok(Running { rx, stdin: Some(stdin), cancel_file: None })
}

/// Windows and macOS: relaunch this program with administrator rights (UAC / the macOS password
/// dialog). An elevated process cannot inherit pipes, so the job, the event log and the cancel
/// flag are exchanged through temp files.
#[cfg(any(windows, target_os = "macos"))]
fn start_elevated(job: &Job, wake: Wake) -> Result<Running, String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot locate executable: {e}"))?;
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("oxiboot-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let (job_p, ev_p, cancel_p) = (dir.join("job.json"), dir.join("events.log"), dir.join("cancel"));
    std::fs::write(&job_p, serde_json::to_string(job).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    std::fs::write(&ev_p, "").map_err(|e| e.to_string())?;
    let mut child = elevate_command(&exe, &job_p, &ev_p, &cancel_p)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot ask for administrator rights: {e}"))?;
    let (tx, rx) = channel();
    let cancel_file = cancel_p.clone();
    std::thread::spawn(move || {
        let mut offset = 0usize;
        let mut terminal = false;
        let mut pump = |terminal: &mut bool| {
            let Ok(bytes) = std::fs::read(&ev_p) else { return };
            while let Some(nl) = bytes[offset..].iter().position(|&b| b == b'\n') {
                let line = String::from_utf8_lossy(&bytes[offset..offset + nl]).into_owned();
                offset += nl + 1;
                if let Ok(e) = serde_json::from_str::<Event>(line.trim()) {
                    *terminal |= matches!(e, Event::Done(_) | Event::Failed(_) | Event::Cancelled);
                    let _ = tx.send(e);
                    wake();
                }
            }
        };
        let status = loop {
            pump(&mut terminal);
            match child.try_wait() {
                Ok(Some(st)) => break Ok(st),
                Ok(None) => std::thread::sleep(std::time::Duration::from_millis(100)),
                Err(e) => break Err(e),
            }
        };
        pump(&mut terminal);
        if !terminal {
            let msg = match status {
                Ok(s) if s.code() == Some(DENIED_EXIT_CODE) => "Administrator permission was denied or cancelled".to_string(),
                Ok(s) => format!("Worker exited unexpectedly ({s})"),
                Err(e) => format!("Worker error: {e}"),
            };
            let _ = tx.send(Event::Failed(msg));
        }
        let _ = std::fs::remove_dir_all(&dir);
        wake();
    });
    Ok(Running { rx, stdin: None, cancel_file: Some(cancel_file) })
}

/// Exit code of the launcher when the user refuses the permission prompt.
#[cfg(windows)]
const DENIED_EXIT_CODE: i32 = 3;
#[cfg(target_os = "macos")]
const DENIED_EXIT_CODE: i32 = 1;

#[cfg(windows)]
fn elevate_command(exe: &std::path::Path, job: &std::path::Path, ev: &std::path::Path, cancel: &std::path::Path) -> Command {
    use std::os::windows::process::CommandExt;
    let mut c = Command::new("powershell.exe");
    c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &powershell_script(exe, job, ev, cancel)])
        .creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    c
}

/// PowerShell that starts the worker elevated (UAC) and waits for it.
pub fn powershell_script(exe: &std::path::Path, job: &std::path::Path, ev: &std::path::Path, cancel: &std::path::Path) -> String {
    let q = |p: &std::path::Path| p.to_string_lossy().replace('\'', "''");
    format!(
        "try {{ Start-Process -FilePath '{}' -ArgumentList '--worker-files','\"{}\"','\"{}\"','\"{}\"' -Verb RunAs -WindowStyle Hidden -Wait }} catch {{ exit 3 }}",
        q(exe),
        q(job),
        q(ev),
        q(cancel)
    )
}

#[cfg(target_os = "macos")]
fn elevate_command(exe: &std::path::Path, job: &std::path::Path, ev: &std::path::Path, cancel: &std::path::Path) -> Command {
    let mut c = Command::new("/usr/bin/osascript");
    c.args(["-e", &osascript_script(exe, job, ev, cancel)]);
    c
}

/// AppleScript that runs the worker as root; macOS shows its own password dialog.
pub fn osascript_script(exe: &std::path::Path, job: &std::path::Path, ev: &std::path::Path, cancel: &std::path::Path) -> String {
    let sh = |p: &std::path::Path| format!("'{}'", p.to_string_lossy().replace('\'', "'\\''"));
    let shell = format!("{} --worker-files {} {} {}", sh(exe), sh(job), sh(ev), sh(cancel));
    let esc = shell.replace('\\', "\\\\").replace('"', "\\\"");
    format!("do shell script \"{esc}\" with administrator privileges")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn osascript_quotes_paths_for_shell_and_applescript() {
        let s = osascript_script(Path::new("/Applications/Oxi Boot.app/Contents/MacOS/oxiboot"), Path::new("/tmp/it's/job.json"), Path::new("/tmp/e"), Path::new("/tmp/c"));
        assert!(s.starts_with("do shell script \"") && s.ends_with("\" with administrator privileges"));
        assert!(s.contains("'/Applications/Oxi Boot.app/Contents/MacOS/oxiboot' --worker-files"));
        // a single quote inside a shell-quoted path becomes '\\'' (and the backslash is doubled for AppleScript)
        assert!(s.contains("it'\\\\''s"));
    }

    #[test]
    fn powershell_script_escapes_single_quotes() {
        let s = powershell_script(Path::new("C:\\Users\\O'Neil\\oxiboot.exe"), Path::new("C:\\t\\job.json"), Path::new("C:\\t\\e.log"), Path::new("C:\\t\\c"));
        assert!(s.contains("O''Neil") && s.contains("-Verb RunAs") && s.contains("--worker-files"));
    }
}
