//! Bluetooth connections between devices already paired in the system settings, used by
//! Ciel Link when there is no network. Works on Windows and Linux.

use std::io::{Read, Write};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::{Listener, find, listen};
#[cfg(windows)]
pub use windows::{Listener, find, listen};

pub trait Line: Read + Write + Send {}
impl<T: Read + Write + Send> Line for T {}
pub type Stream = Box<dyn Line>;

/// Whether this system's Bluetooth can be used.
pub const SUPPORTED: bool = cfg!(any(windows, target_os = "linux"));

#[cfg(not(any(windows, target_os = "linux")))]
mod none {
    use anyhow::{Result, bail};

    use super::Stream;

    pub struct Listener;

    pub fn listen(_: u128, _: impl Fn(Stream) + Send + Sync + 'static) -> Result<Listener> {
        bail!("Bluetooth isn't supported on this system yet")
    }

    pub fn find(_: u128, _: impl FnMut(&mut Stream) -> bool) -> Result<Option<Stream>> {
        Ok(None)
    }
}
#[cfg(not(any(windows, target_os = "linux")))]
pub use none::{Listener, find, listen};

#[cfg(all(test, any(windows, target_os = "linux")))]
mod tests {
    #[test]
    #[ignore = "needs a Bluetooth radio"]
    fn a_service_is_offered_and_looked_for() {
        // One no other device offers.
        let service = 0x0b1e7001_c1e1_4000_8000_000000000001;
        let listener = super::listen(service, |_| {}).unwrap();
        assert!(super::find(service, |_| true).unwrap().is_none());
        drop(listener);
    }
}
