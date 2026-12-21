//! YouTube Music: its pages, the account, and where a song's sound is.

mod catalogue;
mod charts;
mod client;
mod details;
mod edits;
mod history;
mod items;
mod lyrics;
pub mod pages;
pub mod panel;
mod read;
mod regions;
mod session;
mod streams;
mod versions;

use std::time::{SystemTime, UNIX_EPOCH};

pub use catalogue::{Library, Part};
pub use charts::ChartSong;
pub use client::{MUSIC, USER_AGENT, YouTube};
pub use details::Info;
pub(crate) use details::plain;
pub use history::{History, Play, Report, State};
pub use regions::Feed;
pub use session::{Account, Accounts, Channel, Cookies, Login};
pub use streams::{Download, Refusal, Stream, VIDEO_HEIGHT};
pub use versions::Version;

pub(crate) fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.unwrap_or_default().as_secs()
}

/// The page that plays a song in YouTube Music itself.
pub fn web_address(video_id: &str) -> String {
    format!("{MUSIC}/watch?v={video_id}")
}
