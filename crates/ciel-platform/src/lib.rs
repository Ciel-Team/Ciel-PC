//! Everything that depends on the computer Ciel runs on.

pub mod one_copy;
pub mod remux;
#[cfg(windows)]
#[allow(unsafe_code)] // Windows is only reachable through it.
pub mod secrets;
#[cfg(windows)]
#[allow(unsafe_code)] // Media Foundation is only reachable through it.
pub mod video;
#[cfg(windows)]
#[allow(unsafe_code)] // Windows is only reachable through it.
pub mod windows;

/// Tells the person why Ciel can't open, when there is no window to show it in.
pub fn show_problem(text: &str) {
    eprintln!("{text}");
    #[cfg(windows)]
    windows::show_problem(text);
}
