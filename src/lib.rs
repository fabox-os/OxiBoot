//! OxiBoot core: drive discovery, image handling, the privileged worker and a C interface
//! (`ffi`) used by the native macOS app. The egui desktop app is a thin front-end over this.
#![cfg_attr(windows, allow(dead_code))]

pub mod device;
#[cfg(any(target_os = "macos", test))]
pub mod device_mac;
#[cfg(any(windows, test))]
pub mod device_win;
pub mod ffi;
pub mod hash;
pub mod i18n;
pub mod image;
pub mod job;
pub mod runner;
pub mod strings;
pub mod worker;
