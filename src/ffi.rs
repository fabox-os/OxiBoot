//! C interface for the native macOS app (SwiftUI). Everything crosses the boundary as UTF-8
//! C strings: results are JSON, and long jobs report progress through a callback.
//! Strings returned by this module must be released with `oxi_free_string`.

use crate::job::{Event, FsType, Job, PartScheme, Target};
use crate::{device, hash, i18n, image, runner, worker};
use serde_json::json;
use std::ffi::{c_char, c_void, CStr, CString};
use std::sync::atomic::AtomicBool;

fn to_c(s: &str) -> *mut c_char {
    CString::new(s.replace('\0', "")).unwrap_or_default().into_raw()
}

/// # Safety
/// `p` must be null or a valid NUL-terminated string.
unsafe fn from_c(p: *const c_char) -> String {
    if p.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
    }
}

/// Releases a string returned by this library.
///
/// # Safety
/// `p` must come from this library and must not be used afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxi_free_string(p: *mut c_char) {
    if !p.is_null() {
        drop(unsafe { CString::from_raw(p) });
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn oxi_version() -> *mut c_char {
    to_c(env!("CARGO_PKG_VERSION"))
}

/// JSON array of drives: `[{name,path,vendor,model,size,removable,usb,system,mounts}]`.
#[unsafe(no_mangle)]
pub extern "C" fn oxi_list_devices(include_all: i32) -> *mut c_char {
    to_c(&devices_json(include_all != 0))
}

pub fn devices_json(include_all: bool) -> String {
    serde_json::to_string(&device::enumerate(include_all)).unwrap_or_else(|_| "[]".into())
}

pub fn image_json(path: &str) -> String {
    match image::inspect(path) {
        Ok(i) => json!({
            "ok": true,
            "file_size": i.file_size,
            "compression": i.compression.name(),
            "label": i.label,
            "is_iso": i.is_iso,
            "warning": i.dd_warning(),
        }),
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
    }
    .to_string()
}

/// Facts about a disk image: `{ok,file_size,compression,label,is_iso,warning}` or `{ok:false,error}`.
///
/// # Safety
/// `path` must be a valid NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxi_inspect_image(path: *const c_char) -> *mut c_char {
    to_c(&image_json(&unsafe { from_c(path) }))
}

pub fn hash_json(path: &str) -> String {
    match hash::hash_file(path, &AtomicBool::new(false), |_| {}) {
        Ok(h) => json!({ "ok": true, "md5": h.md5, "sha1": h.sha1, "sha256": h.sha256, "sha512": h.sha512 }),
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
    }
    .to_string()
}

/// Checksums of a file (blocking; call from a background thread).
///
/// # Safety
/// `path` must be a valid NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxi_hash_file(path: *const c_char) -> *mut c_char {
    to_c(&hash_json(&unsafe { from_c(path) }))
}

// ------------------------------------------------------------------ languages

/// Code of the language the system asks for (always a supported one).
#[unsafe(no_mangle)]
pub extern "C" fn oxi_detect_language() -> *mut c_char {
    to_c(i18n::detect())
}

/// JSON array `[{"code":"en","name":"English"}, ...]`.
#[unsafe(no_mangle)]
pub extern "C" fn oxi_languages() -> *mut c_char {
    let v: Vec<_> = i18n::LANGS.iter().map(|(c, n)| json!({ "code": c, "name": n })).collect();
    to_c(&serde_json::Value::Array(v).to_string())
}

pub fn strings_json(code: &str) -> String {
    let m: serde_json::Map<String, serde_json::Value> =
        i18n::K::ALL.iter().map(|k| (format!("{k:?}"), json!(i18n::lookup(code, *k)))).collect();
    serde_json::Value::Object(m).to_string()
}

/// JSON object of every UI string for a language, keyed by name (`"TargetDrive"`, ...).
///
/// # Safety
/// `code` must be a valid NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxi_strings(code: *const c_char) -> *mut c_char {
    to_c(&strings_json(&unsafe { from_c(code) }))
}

/// The language the user picked last time, or an empty string for "automatic".
#[unsafe(no_mangle)]
pub extern "C" fn oxi_saved_language() -> *mut c_char {
    to_c(&i18n::I18n::load().choice.unwrap_or_default())
}

/// Remembers the language choice (an empty string means automatic).
///
/// # Safety
/// `code` must be a valid NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxi_save_language(code: *const c_char) {
    let c = unsafe { from_c(code) };
    i18n::I18n::load().set(if c.is_empty() { None } else { Some(c) });
}

// ----------------------------------------------------------------------- jobs

/// Receives one event as JSON: `{"type":"log|status|progress|done|failed|cancelled", ...}`.
pub type EventCb = extern "C" fn(event_json: *const c_char, user: *mut c_void);

struct UserPtr(*mut c_void);
// SAFETY: the caller promises that `user` may be used from any thread.
unsafe impl Send for UserPtr {}

pub struct JobHandle(runner::Canceller);

pub fn event_json(e: &Event) -> String {
    match e {
        Event::Log(t) => json!({ "type": "log", "text": t }),
        Event::Status(t) => json!({ "type": "status", "text": t }),
        Event::Progress(d, t) => json!({ "type": "progress", "done": d, "total": t }),
        Event::Done(t) => json!({ "type": "done", "text": t }),
        Event::Failed(t) => json!({ "type": "failed", "text": t }),
        Event::Cancelled => json!({ "type": "cancelled" }),
    }
    .to_string()
}

fn start_job(job: Job, cb: EventCb, user: *mut c_void) -> *mut JobHandle {
    let user = UserPtr(user);
    let send = move |e: &Event| {
        let s = CString::new(event_json(e)).unwrap_or_default();
        let _ = &user;
        cb(s.as_ptr(), user.0);
    };
    match runner::start(&job, std::sync::Arc::new(|| {})) {
        Ok(mut running) => {
            let canceller = running.canceller();
            std::thread::spawn(move || {
                while let Ok(e) = running.rx.recv() {
                    send(&e);
                    if matches!(e, Event::Done(_) | Event::Failed(_) | Event::Cancelled) {
                        break;
                    }
                }
            });
            Box::into_raw(Box::new(JobHandle(canceller)))
        }
        Err(msg) => {
            send(&Event::Failed(msg));
            std::ptr::null_mut()
        }
    }
}

/// Starts writing an image. Returns a handle for `oxi_job_cancel` / `oxi_job_free` (null if the
/// job could not be started; a `failed` event has then already been delivered).
///
/// # Safety
/// `device` and `image` must be valid NUL-terminated strings; `cb` and `user` must stay valid
/// until a terminal event (`done`, `failed` or `cancelled`) has been delivered.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxi_job_write_image(
    device: *const c_char,
    image: *const c_char,
    verify: i32,
    eject: i32,
    cb: EventCb,
    user: *mut c_void,
) -> *mut JobHandle {
    let job = Job::WriteImage { device: unsafe { from_c(device) }, image: unsafe { from_c(image) }, verify: verify != 0, eject: eject != 0 };
    start_job(job, cb, user)
}

/// Starts formatting. `scheme`: 0 = MBR, 1 = GPT. `fs`: 0 = FAT32, 1 = exFAT.
///
/// # Safety
/// Same requirements as `oxi_job_write_image`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxi_job_format(
    device: *const c_char,
    scheme: i32,
    fs: i32,
    label: *const c_char,
    quick: i32,
    cb: EventCb,
    user: *mut c_void,
) -> *mut JobHandle {
    let job = Job::Format {
        device: unsafe { from_c(device) },
        scheme: if scheme == 1 { PartScheme::Gpt } else { PartScheme::Mbr },
        fs: if fs == 1 { FsType::ExFat } else { FsType::Fat32 },
        label: unsafe { from_c(label) },
        quick: quick != 0,
        target: Target::BiosUefi,
        cluster: 0,
    };
    start_job(job, cb, user)
}

/// Starts the destructive read/write drive test.
///
/// # Safety
/// Same requirements as `oxi_job_write_image`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxi_job_bad_blocks(device: *const c_char, passes: i32, cb: EventCb, user: *mut c_void) -> *mut JobHandle {
    start_job(Job::BadBlocks { device: unsafe { from_c(device) }, passes: passes.clamp(1, 4) as u32 }, cb, user)
}

/// Asks a running job to stop. It finishes with a `cancelled` (or `failed`) event.
///
/// # Safety
/// `h` must be a live handle from one of the `oxi_job_*` starters.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxi_job_cancel(h: *mut JobHandle) {
    if let Some(h) = unsafe { h.as_ref() } {
        h.0.cancel();
    }
}

/// Releases a job handle (after the terminal event).
///
/// # Safety
/// `h` must come from an `oxi_job_*` starter and must not be used afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxi_job_free(h: *mut JobHandle) {
    if !h.is_null() {
        drop(unsafe { Box::from_raw(h) });
    }
}

// ------------------------------------------------------- privileged worker entry

/// Entry point of the elevated process: `OxiBoot --worker-files <job> <events> <cancel>`.
///
/// # Safety
/// The arguments must be valid NUL-terminated strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn oxi_run_worker_files(job: *const c_char, events: *const c_char, cancel: *const c_char) -> i32 {
    worker::run_files(&unsafe { from_c(job) }, &unsafe { from_c(events) }, &unsafe { from_c(cancel) })
}

/// Entry point of the pipe-based worker (`OxiBoot --worker`, used when already root).
#[unsafe(no_mangle)]
pub extern "C" fn oxi_run_worker_stdio() -> i32 {
    worker::run_stdio()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_json_has_a_type_tag() {
        let v: serde_json::Value = serde_json::from_str(&event_json(&Event::Progress(5, 10))).unwrap();
        assert_eq!((v["type"].as_str(), v["done"].as_u64(), v["total"].as_u64()), (Some("progress"), Some(5), Some(10)));
        assert_eq!(serde_json::from_str::<serde_json::Value>(&event_json(&Event::Cancelled)).unwrap()["type"], "cancelled");
        assert_eq!(serde_json::from_str::<serde_json::Value>(&event_json(&Event::Failed("x".into()))).unwrap()["text"], "x");
    }

    #[test]
    fn strings_cover_every_key_and_language() {
        for (code, _) in i18n::LANGS {
            let v: serde_json::Value = serde_json::from_str(&strings_json(code)).unwrap();
            assert_eq!(v.as_object().unwrap().len(), i18n::K::ALL.len(), "{code}");
            assert!(v["TargetDrive"].as_str().is_some_and(|s| !s.is_empty()));
        }
    }

    #[test]
    fn image_json_reports_errors_and_facts() {
        assert!(image_json("/nonexistent/x.iso").contains("\"ok\":false"));
        let p = std::env::temp_dir().join(format!("oxi-ffi-{}.img", std::process::id()));
        std::fs::write(&p, vec![0u8; 4096]).unwrap();
        let j: serde_json::Value = serde_json::from_str(&image_json(p.to_str().unwrap())).unwrap();
        assert_eq!((j["ok"].as_bool(), j["file_size"].as_u64(), j["compression"].as_str()), (Some(true), Some(4096), Some("none")));
        std::fs::remove_file(p).ok();
    }

    #[test]
    fn hash_json_matches_known_digest() {
        let p = std::env::temp_dir().join(format!("oxi-ffi-h-{}.bin", std::process::id()));
        std::fs::write(&p, b"abc").unwrap();
        let j: serde_json::Value = serde_json::from_str(&hash_json(p.to_str().unwrap())).unwrap();
        assert_eq!(j["md5"], "900150983cd24fb0d6963f7d28e17f72");
        std::fs::remove_file(p).ok();
    }

    #[test]
    fn c_strings_round_trip() {
        let p = to_c("héllo");
        assert_eq!(unsafe { from_c(p) }, "héllo");
        unsafe { oxi_free_string(p) };
        assert_eq!(unsafe { from_c(std::ptr::null()) }, "");
    }
}
