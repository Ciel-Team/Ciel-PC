//! Makes sound: decoding, jumping, fading from song to song, and the speakers.

mod decode;
mod mix;
mod remote;
mod resample;
mod song;
mod speaker;

pub use mix::Voice;
pub use remote::RemoteFile;
pub use song::Song;
pub use speaker::Speaker;

/// Everything is mixed at this rate. It is Opus's own, so most songs stay untouched.
const RATE: u32 = 48_000;

/// One moment of sound: left and right.
type Frame = [f32; 2];
