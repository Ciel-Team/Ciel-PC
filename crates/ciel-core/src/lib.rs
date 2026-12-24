//! What Ciel knows, without any screen, sound or operating system in it.

pub mod accounts;
pub mod addons;
pub mod ai_music;
pub mod apple;
pub mod backup;
pub mod canvas;
pub mod choices;
pub mod christmas;
pub mod connect;
pub mod downloads;
pub mod feed;
pub mod identity;
pub mod link;
pub mod links;
pub mod lyrics;
pub mod matching;
pub mod migration;
pub mod model;
pub mod moods;
pub mod party;
pub mod picks;
pub mod pictures;
pub mod player;
pub mod presence;
pub mod replay;
pub mod scrobble;
pub mod signature;
pub mod spotify;
pub mod store;
#[cfg(test)]
mod stress;
pub mod studio;
mod time;
pub mod updates;
pub mod youtube;

pub use time::{clock, unix_ms};
