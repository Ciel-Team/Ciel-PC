//! Makes sound: decoding, jumping, fading from song to song, and the speakers.

mod decode;
pub use decode::{Format, decode_all};
pub mod analysis;
pub mod automix;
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

/// Everything is mixed at this rate. It is Opus's own, so most songs stay untouched.
pub const RATE: u32 = 48_000;

/// One moment of sound: left and right.
pub type Frame = [f32; 2];

/// The models' runtime, for the app's own models.
pub use ort;
