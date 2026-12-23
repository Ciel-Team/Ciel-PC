//! Everything Ciel saves, in the same six files as version 2.

mod json_file;
mod library;

use std::path::Path;

use anyhow::Result;
pub use json_file::{JsonFile, Layout};
pub use library::Library;

pub struct Store {
    pub settings: JsonFile,
    pub playback: JsonFile,
    pub desktop: JsonFile,
    pub extension: JsonFile,
    pub connect: JsonFile,
    pub addons: JsonFile,
}

impl Store {
    pub fn open(profile: &Path, library: &Library) -> Result<Self> {
        let config = library.root.join("config");
        let file = |name: &str| JsonFile::open(profile.join(name), Layout::Compact);
        Ok(Self {
            settings: JsonFile::open(config.join("settings.json"), Layout::Pretty)?,
            playback: JsonFile::open(config.join("playback.json"), Layout::Pretty)?,
            desktop: file("ciel-desktop.json")?,
            extension: file("ciel-extension.json")?,
            connect: file("ciel-connect.json")?,
            addons: file("ciel-addons.json")?,
        })
    }

    /// Writes whatever changed. Every file is tried, and the first problem is reported.
    pub fn save(&mut self) -> Result<()> {
        [
            &mut self.settings,
            &mut self.playback,
            &mut self.desktop,
            &mut self.extension,
            &mut self.connect,
            &mut self.addons,
        ]
        .map(JsonFile::save)
        .into_iter()
        .collect()
    }
}
