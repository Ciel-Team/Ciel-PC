//! Moving covers (Ciel Canvas and Apple Music) and the picture at the top of an artist
//! page. Each lookup asks a server, so call these off the interface thread.

use std::sync::{Arc, OnceLock};

use anyhow::Result;
use ciel_core::{
    apple::{Apple, ArtistArt, Motion, Quality},
    canvas,
    model::Track,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::online::Online;

const KEY: &str = "apple";

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub artist_art: bool,
    pub motion: bool,
    pub motion_quality: Quality,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            artist_art: true,
            motion: true,
            motion_quality: Quality::Auto,
        }
    }
}

impl Settings {
    pub fn read(online: &Online) -> Self {
        let saved = online.store().settings.get(KEY).cloned();
        let saved = saved.and_then(|saved| serde_json::from_value(saved).ok());
        saved.unwrap_or_default()
    }

    pub fn keep(self, online: &Online) {
        online.keep(KEY, json!(self));
    }
}

/// Apple's catalogue where the person is, asked for the first time it is needed.
#[derive(Clone, Default)]
pub struct Covers(Arc<OnceLock<Apple>>);

impl Covers {
    fn apple(&self, online: &Online) -> Result<&Apple> {
        if let Some(apple) = self.0.get() {
            return Ok(apple);
        }
        let youtube = online.youtube()?;
        Ok(self.0.get_or_init(|| Apple::new(youtube.country())))
    }

    /// Apple's moving cover for a song.
    pub fn song(&self, online: &Online, track: &Track) -> Result<Option<Vec<u8>>> {
        let album = track.album.as_ref().map_or("", |album| &album.name);
        let artist = track.artist_line();
        let motion = self
            .apple(online)?
            .song_motion(&track.title, &artist, album)?;
        motion.map(|motion| self.clip(online, &motion)).transpose()
    }

    /// The song's own Canvas, as Ciel keeps it.
    pub fn canvas(&self, track: &Track) -> Result<Option<Vec<u8>>> {
        canvas::clip(track)
    }

    pub fn album(&self, online: &Online, album: &str, artists: &str) -> Result<Option<Vec<u8>>> {
        let motion = self.apple(online)?.album_motion(album, artists)?;
        motion.map(|motion| self.clip(online, &motion)).transpose()
    }

    pub fn artist(&self, online: &Online, name: &str) -> Result<Option<ArtistArt>> {
        self.apple(online)?.artist(name)
    }

    pub fn clip(&self, online: &Online, motion: &Motion) -> Result<Vec<u8>> {
        let quality = Settings::read(online).motion_quality;
        self.apple(online)?.clip(motion, quality)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_choices_as_2x_does() {
        let saved = json!({ "artistArt": false, "motion": true, "motionQuality": "high" });
        let settings: Settings = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(settings.motion_quality, Quality::High);
        assert_eq!(json!(settings), saved);
        let none: Settings = serde_json::from_value(json!({})).unwrap();
        assert_eq!(none, Settings::default());
    }
}
