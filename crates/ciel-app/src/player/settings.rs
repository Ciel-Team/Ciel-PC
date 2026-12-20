//! The player's settings, under the names 2.x gives them.

use ciel_core::{player::Repeat, store::JsonFile};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const KEY: &str = "player";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub shuffle: bool,
    pub repeat: Repeat,
    pub autoplay: bool,
    pub volume: f64,
    pub muted: bool,
    pub crossfade_sec: f64,
    pub automix: bool,
    pub automix_bars: f64,
    /// How much of the vocal Karaoke leaves: 1 all of it.
    pub karaoke_level: f64,
    /// The sleep timer fades the last 30 seconds out.
    pub sleep_fade_out: bool,
    /// The sleep timer's Custom length, in minutes.
    pub sleep_minutes: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            shuffle: false,
            repeat: Repeat::Off,
            autoplay: true,
            volume: 1.0,
            muted: false,
            crossfade_sec: 0.0,
            automix: false,
            automix_bars: 16.0,
            karaoke_level: 0.2,
            sleep_fade_out: true,
            sleep_minutes: 90,
        }
    }
}

impl Settings {
    pub fn read(file: &JsonFile) -> Self {
        let saved = file.get(KEY).cloned().unwrap_or_default();
        serde_json::from_value(saved).unwrap_or_default()
    }

    /// Keeps 2.x's entries that aren't used yet.
    pub fn keep(&self, file: &mut JsonFile) {
        let mut all = file.get(KEY).cloned().unwrap_or(json!({}));
        if let (Some(all), Value::Object(ours)) = (all.as_object_mut(), json!(self)) {
            all.extend(ours);
        }
        file.set(KEY, all);
    }
}
