//! Audio Lab's settings, under 2.x's names and within 2.x's limits.

use serde::{Deserialize, Serialize};

/// The five bands' centres, in Hz.
pub const BANDS: [f32; 5] = [60.0, 250.0, 1000.0, 4000.0, 12000.0];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Spatial {
    #[default]
    Widen,
    Crossfeed,
    Speakers,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Equalizer {
    #[default]
    Dynamic,
    Manual,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub spatial: bool,
    pub spatial_mode: Spatial,
    pub spatial_amount: f32,
    pub crossfeed_cutoff: f32,
    pub crossfeed_feed: f32,
    pub speaker_angle: f32,
    #[serde(rename = "eightD")]
    pub eight_d: bool,
    #[serde(rename = "eightDSpeed")]
    pub eight_d_speed: f32,
    #[serde(rename = "eightDDepth")]
    pub eight_d_depth: f32,
    pub reverb: bool,
    pub reverb_mix: f32,
    pub reverb_room_size: f32,
    pub reverb_damping: f32,
    pub reverb_wet: f32,
    pub reverb_dry: f32,
    pub reverb_width: f32,
    pub reverb_pre_delay: f32,
    pub reverb_low_cut: f32,
    pub equalizer: bool,
    pub equalizer_mode: Equalizer,
    pub tone_x: f32,
    pub tone_y: f32,
    pub tone_focused: bool,
    pub balance: f32,
    pub bands: Vec<f32>,
    /// Times as fast, over everything that plays.
    pub speed: f32,
    /// Semitones up or down.
    pub pitch: f32,
    /// Another speed leaves the pitch alone.
    pub keep_pitch: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            spatial: false,
            spatial_mode: Spatial::Widen,
            spatial_amount: 1.0,
            crossfeed_cutoff: 700.0,
            crossfeed_feed: 4.5,
            speaker_angle: 30.0,
            eight_d: false,
            eight_d_speed: 0.15,
            eight_d_depth: 0.85,
            reverb: false,
            reverb_mix: 0.5,
            reverb_room_size: 0.55,
            reverb_damping: 0.45,
            reverb_wet: 0.6,
            reverb_dry: 1.0,
            reverb_width: 1.0,
            reverb_pre_delay: 12.0,
            reverb_low_cut: 180.0,
            equalizer: false,
            equalizer_mode: Equalizer::Dynamic,
            tone_x: 0.0,
            tone_y: 0.0,
            tone_focused: false,
            balance: 0.0,
            bands: vec![0.0; BANDS.len()],
            speed: 1.0,
            pitch: 0.0,
            keep_pitch: true,
        }
    }
}

impl Settings {
    /// Brings every value inside its limits, as 2.x does when it reads them.
    pub fn normalized(mut self) -> Self {
        let defaults = Self::default();
        let limit = |value: &mut f32, low: f32, high: f32, default: f32| {
            *value = if value.is_finite() {
                value.clamp(low, high)
            } else {
                default
            };
        };
        limit(&mut self.spatial_amount, 0.0, 1.0, defaults.spatial_amount);
        limit(
            &mut self.crossfeed_cutoff,
            300.0,
            2000.0,
            defaults.crossfeed_cutoff,
        );
        limit(&mut self.crossfeed_feed, 1.0, 15.0, defaults.crossfeed_feed);
        limit(&mut self.speaker_angle, 5.0, 90.0, defaults.speaker_angle);
        limit(&mut self.eight_d_speed, 0.05, 0.5, defaults.eight_d_speed);
        limit(&mut self.eight_d_depth, 0.0, 1.0, defaults.eight_d_depth);
        for value in [
            &mut self.reverb_mix,
            &mut self.reverb_room_size,
            &mut self.reverb_damping,
            &mut self.reverb_wet,
            &mut self.reverb_dry,
            &mut self.reverb_width,
        ] {
            limit(value, 0.0, 1.0, 0.5);
        }
        limit(
            &mut self.reverb_pre_delay,
            0.0,
            150.0,
            defaults.reverb_pre_delay,
        );
        limit(
            &mut self.reverb_low_cut,
            10.0,
            2000.0,
            defaults.reverb_low_cut,
        );
        for tone in [&mut self.tone_x, &mut self.tone_y] {
            limit(tone, -5.0, 5.0, 0.0);
            *tone = tone.round();
        }
        limit(&mut self.balance, -1.0, 1.0, 0.0);
        limit(&mut self.speed, 0.5, 2.0, 1.0);
        limit(&mut self.pitch, -12.0, 12.0, 0.0);
        let bands = (0..BANDS.len()).map(|i| self.bands.get(i).copied().unwrap_or(0.0));
        self.bands = bands
            .map(|gain| {
                if gain.is_finite() {
                    gain.clamp(-12.0, 12.0)
                } else {
                    0.0
                }
            })
            .collect();
        self
    }

    /// Whether anything changes the sound at all.
    pub fn changes_sound(&self) -> bool {
        (self.spatial && self.spatial_amount > 0.0) || self.eight_d || self.reverb || self.equalizer
    }
}

/// The equaliser's ready-made band settings, as in 2.x: 60 Hz to 12 kHz.
pub const PRESETS: [(&str, [f32; 5]); 9] = [
    ("Flat", [0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Bass Boost", [6.0, 4.0, 0.0, 0.0, 1.0]),
    ("Treble Boost", [0.0, 0.0, 1.0, 4.0, 6.0]),
    ("Vocal", [-2.0, -1.0, 4.0, 3.0, 0.0]),
    ("Rock", [5.0, 2.0, -2.0, 3.0, 5.0]),
    ("Electronic", [6.0, 2.0, -1.0, 3.0, 5.0]),
    ("Acoustic", [3.0, 2.0, 1.0, 3.0, 2.0]),
    ("Warm", [3.0, 3.0, 1.0, -1.0, -2.0]),
    ("Classical", [3.0, 1.0, 0.0, 2.0, 3.0]),
];

/// The room presets: size, damping, mix and pre-delay.
pub const ROOMS: [(&str, [f32; 4]); 3] = [
    ("Small", [0.2, 0.7, 0.28, 4.0]),
    ("Hall", [0.72, 0.35, 0.48, 18.0]),
    ("Plate", [0.48, 0.22, 0.42, 9.0]),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_2x_saves_and_keeps_its_limits() {
        let saved = r#"{"spatial":true,"spatialMode":"Crossfeed","eightD":true,"eightDSpeed":9,
            "equalizerMode":"Manual","bands":[20,-3],"toneX":2.6,"reverbLowCut":5,"extra":1}"#;
        let settings: Settings = serde_json::from_str(saved).unwrap();
        let settings = settings.normalized();
        assert_eq!(settings.spatial_mode, Spatial::Crossfeed);
        assert!(settings.eight_d && settings.eight_d_speed == 0.5);
        assert_eq!(settings.bands, [12.0, -3.0, 0.0, 0.0, 0.0]);
        assert_eq!((settings.tone_x, settings.reverb_low_cut), (3.0, 10.0));
        let written = serde_json::to_value(&settings).unwrap();
        assert!(written.get("eightDDepth").is_some() && written.get("reverbPreDelay").is_some());
    }
}
