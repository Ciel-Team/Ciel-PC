//! Makes sound: decoding, seeking, fading between songs, and the speakers.

mod decode;
pub use decode::{Format, decode_all, decode_start};
pub mod analysis;
pub mod automix;
pub mod fakeprint;
pub mod karaoke;
pub mod lab;
mod mix;
mod remote;
mod resample;
mod song;
mod speaker;
mod spectrum;
pub mod stretch;
mod tags;

pub use mix::Voice;
pub use remote::RemoteFile;
pub use song::Song;
pub use speaker::{Fill, Outlet, Speaker, default_speakers};
pub use spectrum::{BARS, levels};
pub use tags::{Tags, cover, tags};

/// Everything is mixed at this rate. It is Opus's own, so most songs need no conversion.
pub const RATE: u32 = 48_000;

/// One sample: left and right.
pub type Frame = [f32; 2];

/// The models' runtime, for the app's own models.
pub use ort;
