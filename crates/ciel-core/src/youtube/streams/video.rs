//! A music video's picture, without its sound.

use serde_json::Value;

use super::{Refusal, Stream, YouTube};
use crate::youtube::read::list;

/// A music video's picture in H.264, which every decoder here can read, by height: 4K,
/// 2K, 1080p and 720p (each also at 60 fps), 480p, 360p, 240p and 144p.
const PICTURES: [(u32, u64); 10] = [
    (2160, 266),
    (1440, 264),
    (1080, 137),
    (1080, 299),
    (720, 136),
    (720, 298),
    (480, 135),
    (360, 134),
    (240, 133),
    (144, 160),
];
/// The default video height until the user picks another.
pub const VIDEO_HEIGHT: u32 = 720;
/// Narrower than this is a still cover served as a video, not a music video.
const MIN_ASPECT: f64 = 1.2;

/// What a song's music video comes in.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    /// Width over height, such as 16/9.
    pub aspect: f64,
    /// Tallest first.
    pub heights: Vec<u32>,
}

impl YouTube {
    /// Where a video's picture is: the tallest up to `most`, or the shortest above it when
    /// the video has none that small.
    pub fn video(&self, id: &str, most: u32) -> Result<Stream, Refusal> {
        let (under, over): (Vec<_>, Vec<_>) = PICTURES.iter().partition(|(h, _)| *h <= most);
        let wanted: Vec<u64> = under
            .iter()
            .chain(over.iter().rev())
            .map(|(_, itag)| *itag)
            .collect();
        self.find(id, &wanted).map_err(|_| Refusal {
            reason: "This song has no video.".into(),
            settled: true,
        })
    }

    /// The song's music video, when it has one.
    pub fn picture(&self, id: &str) -> Option<Picture> {
        let answer = self.ask_player(id).ok()?;
        read_picture(&answer["streamingData"]["adaptiveFormats"])
    }

    /// The heights a video's picture comes in, tallest first.
    // shortcut: asks YouTube again instead of keeping what `video` was told, so one extra
    // request per video. Share the answer if videos start slowly.
    pub fn video_heights(&self, id: &str) -> Vec<u32> {
        let Ok(answer) = self.ask_player(id) else {
            return Vec::new();
        };
        heights(&answer["streamingData"]["adaptiveFormats"])
    }

    /// Saves a video's picture to a file, part by part, as Ciel fetches sound.
    pub fn save_video(&self, id: &str, most: u32, file: &std::path::Path) -> anyhow::Result<()> {
        let stream = self.video(id, most)?;
        Ok(std::fs::write(file, self.read_all(&stream, |_| true)?)?)
    }
}

fn read_picture(formats: &Value) -> Option<Picture> {
    let side = |format: &Value, key: &str| format[key].as_f64().filter(|size| *size > 0.0);
    let (width, height) = list(formats)
        .iter()
        .filter_map(|format| Some((side(format, "width")?, side(format, "height")?)))
        .max_by(|a, b| (a.0 * a.1).total_cmp(&(b.0 * b.1)))?;
    let aspect = width / height;
    let heights = heights(formats);
    (aspect >= MIN_ASPECT && !heights.is_empty()).then_some(Picture { aspect, heights })
}

pub(super) fn heights(formats: &Value) -> Vec<u32> {
    let offered = |itag: u64| list(formats).iter().any(|format| format["itag"] == itag);
    let mut heights: Vec<u32> = PICTURES
        .iter()
        .filter(|(_, itag)| offered(*itag))
        .map(|(height, _)| *height)
        .collect();
    heights.dedup();
    heights
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_square_picture_is_not_a_music_video() {
        let format = |width, height| json!([{ "itag": 136, "width": width, "height": height }]);
        assert_eq!(read_picture(&format(720, 720)), None);
        let wide = read_picture(&format(1280, 720)).unwrap();
        assert_eq!(wide.heights, [720]);
        assert!((wide.aspect - 16.0 / 9.0).abs() < 1e-9);
        assert_eq!(read_picture(&json!([{ "itag": 251 }])), None);
    }
}
