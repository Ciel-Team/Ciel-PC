//! YouTube Music: its pages, the account, and where a song's sound is.

mod artist_catalog;
mod best_part;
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

pub use catalogue::{Library, Part};
pub use charts::ChartSong;
pub use client::{MUSIC, USER_AGENT, YouTube};
pub use details::Info;
pub(crate) use details::plain;
pub use history::{History, Play, Report, State};
pub use read::seconds;
pub use regions::{Chip, Feed};
pub use session::{Account, Accounts, Channel, Cookies, Login};
pub use streams::{Download, Picture, Refusal, Stream, VIDEO_HEIGHT};
pub use versions::Version;

/// The page that plays a song in YouTube Music itself.
pub fn web_address(video_id: &str) -> String {
    format!("{MUSIC}/watch?v={video_id}")
}
