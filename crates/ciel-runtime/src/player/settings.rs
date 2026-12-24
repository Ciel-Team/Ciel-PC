//! The player's settings, with version 2's names.

use ciel_audio::automix::AUTO_BARS;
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
    /// How many bars Automix may blend over, or `AUTO_BARS` to choose for each pair.
    #[serde(rename = "automixBlend")]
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
            automix_bars: AUTO_BARS,
            karaoke_level: 0.2,
            sleep_fade_out: true,
            sleep_minutes: 90,
        }
    }
}

impl Settings {
    pub fn read(file: &JsonFile) -> Self {
        Self::from_saved(file.get(KEY).cloned().unwrap_or_default())
    }

    fn from_saved(saved: Value) -> Self {
        // A length picked before Automatic existed stays; 16 was only the default.
        let picked = match saved.get("automixBlend") {
            Some(_) => None,
            None => saved["automixBars"].as_f64().filter(|bars| *bars != 16.0),
        };
        let mut settings: Self = serde_json::from_value(saved).unwrap_or_default();
        if let Some(bars) = picked {
            settings.automix_bars = bars;
        }
        settings
    }

    /// Keeps version 2 entries that are not used yet.
    pub fn keep(&self, file: &mut JsonFile) {
        let mut all = file.get(KEY).cloned().unwrap_or(json!({}));
        if let (Some(all), Value::Object(ours)) = (all.as_object_mut(), json!(self)) {
            all.extend(ours);
        }
        file.set(KEY, all);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_old_default_blend_becomes_automatic_and_a_picked_one_stays() {
        let bars = |saved| Settings::from_saved(saved).automix_bars;
        assert_eq!(bars(json!({ "automixBars": 16.0 })), AUTO_BARS);
        assert_eq!(bars(json!({ "automixBars": 8.0 })), 8.0);
        assert_eq!(
            bars(json!({ "automixBars": 8.0, "automixBlend": 16.0 })),
            16.0
        );
    }
}
