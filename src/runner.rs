//! GUI-side process management: launches the privileged worker (via `pkexec` when
//! not already root) and forwards its events to the UI thread.

use crate::job::{Event, Job};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};

pub struct Running {
    pub rx: Receiver<Event>,
    stdin: Option<ChildStdin>,
}

impl Running {
    pub fn cancel(&mut self) {
        if let Some(s) = self.stdin.as_mut() {
            let _ = writeln!(s, "cancel");
            let _ = s.flush();
        }
    }
}

pub fn is_root() -> bool {
    // SAFETY: geteuid has no preconditions.
    unsafe { libc::geteuid() == 0 }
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

pub fn start(job: &Job, ctx: eframe::egui::Context) -> Result<Running, String> {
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
                ctx.request_repaint();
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
        ctx.request_repaint();
    });
    Ok(Running { rx, stdin: Some(stdin) })
}
