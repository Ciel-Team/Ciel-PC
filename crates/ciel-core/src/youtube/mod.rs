//! YouTube Music: its pages, the account, and where a song's sound is.

mod catalogue;
mod client;
mod history;
mod items;
pub mod pages;
mod read;
mod regions;
mod session;
mod streams;

use std::time::{SystemTime, UNIX_EPOCH};

pub use catalogue::{Library, Part};
pub use client::{MUSIC, USER_AGENT, YouTube};
pub use history::{History, Play, Report, State};
pub use regions::Feed;
pub use session::{Account, Accounts, Channel, Cookies, Login};
pub use streams::{Download, Refusal, Stream};

pub(crate) fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.unwrap_or_default().as_secs()
}

/// The page that plays a song in YouTube Music itself.
pub fn web_address(video_id: &str) -> String {
    format!("{MUSIC}/watch?v={video_id}")
}
