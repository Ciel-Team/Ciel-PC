//! Ciel without a window: one player and one signed-in session. Whatever draws the window
//! goes through here and never creates a second player.

pub mod ai_sound;
pub mod connect;
pub mod discord;
pub mod downloading;
pub mod drive;
pub mod feeds;
pub mod files;
pub mod link;
pub mod lyrics;
pub mod models;
pub mod motion;
pub mod online;
pub mod own_library;
pub mod party;
pub mod player;
pub mod radio;
pub mod replay;
mod runtime;
pub mod scrobbling;
pub mod sharpen;
pub mod spotify;
pub mod text_model;
pub mod year_by_year;

pub use runtime::{Runtime, Snapshot};
