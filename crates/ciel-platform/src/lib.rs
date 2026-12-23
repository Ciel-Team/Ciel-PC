//! Everything that depends on the computer Ciel runs on.

pub mod bluetooth;
#[cfg(windows)]
#[allow(unsafe_code)] // The clipboard is only reachable through it.
pub mod clipboard;
pub mod discord;
#[cfg(windows)]
#[allow(unsafe_code)] // WASAPI is only reachable through it.
pub mod exclusive;
#[cfg(windows)]
#[allow(unsafe_code)] // Windows is only reachable through it.
pub mod folders;
pub mod locale;
pub mod mac;
pub mod media;
pub mod notify;
pub mod one_copy;
pub mod open;
pub mod outputs;
pub mod remux;
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
#[allow(unsafe_code)] // Windows is only reachable through it.
pub mod secrets;
#[cfg(windows)]
#[allow(unsafe_code)] // Windows is only reachable through it.
pub mod shell;
pub mod startup;
#[cfg(windows)]
#[allow(unsafe_code)] // Media Foundation is only reachable through it.
pub mod video;
#[cfg(target_os = "macos")]
#[allow(unsafe_code)] // AVFoundation is only reachable through it.
#[path = "video_mac.rs"]
pub mod video;
#[cfg(windows)]
#[allow(unsafe_code)] // Windows is only reachable through it.
pub mod windows;

/// Tells the user why Ciel cannot open, when there is no window to show it in.
pub fn show_problem(text: &str) {
    eprintln!("{text}");
    #[cfg(windows)]
    windows::show_problem(text);
}
