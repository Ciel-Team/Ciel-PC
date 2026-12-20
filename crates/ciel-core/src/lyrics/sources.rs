//! Who provides lyrics, in the order they are asked by default, and what they are asked.

use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::{model::Track, store::JsonFile};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    LrcRed,
    Bini,
    BetterLyrics,
    BetterLyricsPortato,
    LyricsPlus,
    Unison,
    YoutubeCaptions,
    YoutubeMusic,
    Kugou,
    Lrclib,
    Genius,
}

impl Source {
    pub const ALL: [Self; 11] = [
        Self::LrcRed,
        Self::Bini,
        Self::BetterLyrics,
        Self::BetterLyricsPortato,
        Self::LyricsPlus,
        Self::Unison,
        Self::YoutubeCaptions,
        Self::YoutubeMusic,
        Self::Kugou,
        Self::Lrclib,
        Self::Genius,
    ];

    /// Its name, and a line about it.
    pub fn about(self) -> (&'static str, &'static str) {
        match self {
            Self::LrcRed => (
                "lrc.red",
                "Apple timings by recording, syllable by syllable",
            ),
            Self::Bini => (
                "BiniLyrics",
                "The same Apple timings, matched on the recording itself",
            ),
            Self::BetterLyrics => ("BetterLyrics", "Apple Music timings, word by word"),
            Self::BetterLyricsPortato => (
                "BetterLyrics Portato",
                "QQ Music karaoke timings through BetterLyrics",
            ),
            Self::LyricsPlus => ("LyricsPlus", "Syllable by syllable, on community mirrors"),
            Self::Unison => (
                "Unison",
                "Contributed by listeners, so it has what nobody licensed",
            ),
            Self::YoutubeCaptions => (
                "YouTube captions",
                "Timed captions matched to the exact playing video",
            ),
            Self::YoutubeMusic => (
                "YouTube Music",
                "Timed lyrics from the playing video’s Lyrics tab",
            ),
            Self::Kugou => ("KuGou", "Whole lines, strong outside the English catalogue"),
            Self::Lrclib => ("LRCLIB", "Whole lines only, and always up"),
            Self::Genius => ("Genius", "Plain text fallback, massive web catalogue"),
        }
    }
}

/// Which providers are asked, and in what order, under the names 2.x saves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    #[serde(deserialize_with = "known")]
    pub order: Vec<Source>,
    #[serde(deserialize_with = "known")]
    pub disabled: Vec<Source>,
    /// Looks past a provider with whole lines for one with words.
    pub prefer_syllables: bool,
    /// How much later than the song the lyrics run, in milliseconds.
    pub offset_ms: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            order: Source::ALL.into(),
            disabled: Vec::new(),
            prefer_syllables: false,
            offset_ms: 0.0,
        }
    }
}

/// Drops providers this version doesn't know.
fn known<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Vec<Source>, D::Error> {
    let all = Vec::<serde_json::Value>::deserialize(from)?;
    let read = all.into_iter().map(serde_json::from_value);
    Ok(read.filter_map(Result::ok).collect())
}

impl Settings {
    pub const MOST_OFFSET: f64 = 5000.0;
    /// Where 2.x keeps them.
    pub const KEY: &str = "lyrics";

    pub fn read(file: &JsonFile) -> Self {
        let saved = file.get(Self::KEY).cloned().unwrap_or_default();
        let settings: Self = serde_json::from_value(saved).unwrap_or_default();
        settings.complete()
    }

    /// Puts a provider this version added right after the one it follows by default.
    pub fn complete(mut self) -> Self {
        let mut order: Vec<Source> = Vec::new();
        for source in self.order {
            if !order.contains(&source) {
                order.push(source);
            }
        }
        for (i, source) in Source::ALL.into_iter().enumerate() {
            if !order.contains(&source) {
                let before = Source::ALL[..i].iter().rev();
                let place = before.filter_map(|b| order.iter().position(|o| o == b));
                order.insert(place.map(|at| at + 1).next().unwrap_or(0), source);
            }
        }
        self.order = order;
        self.offset_ms = self.offset_ms.clamp(-Self::MOST_OFFSET, Self::MOST_OFFSET);
        self
    }

    pub fn enabled(&self) -> Vec<Source> {
        let order = self.order.iter().copied();
        order.filter(|s| !self.disabled.contains(s)).collect()
    }

    pub fn shift(&mut self, source: Source, by: isize) {
        let at = self.order.iter().position(|s| *s == source);
        if let Some(at) = at
            && let Some(to) = at
                .checked_add_signed(by)
                .filter(|to| *to < self.order.len())
        {
            self.order.swap(at, to);
        }
    }
}

/// What the providers are asked.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Query {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    /// Zero when nobody knows.
    pub seconds: f64,
    /// The recording's own number, once a provider has named it.
    pub isrc: Option<String>,
}

impl Query {
    pub fn new(track: &Track) -> Self {
        Self {
            id: track.video_id.clone(),
            title: clean_title(&track.title),
            artist: track.artist_line().replace(" - Topic", "").trim().into(),
            album: track.album.as_ref().map(|album| album.name.clone()),
            seconds: track.duration_sec.unwrap_or_default(),
            isrc: None,
        }
    }
}

/// A title as lyrics providers know it: without guests and packaging such as "(Official
/// Video)", but with words that name a version.
fn clean_title(title: &str) -> String {
    static NOISE: LazyLock<[Regex; 5]> = LazyLock::new(|| {
        [
            r"(?i)\s*[(\[]\s*(feat|ft|featuring|with)\b[^)\]]*[)\]]",
            r"(?i)\s+(feat|ft|featuring)\.?\s+.*$",
            r"(?i)\s*[(\[]\s*(official\s*)?(music\s*)?(video|audio|visuali[sz]er|lyrics?\s*video|lyrics?|m/?v|hd|hq|4k|full\s*song)\s*[)\]]",
            r"(?i)\s*[(\[]\s*official\s*[)\]]",
            r"\s+",
        ]
        .map(|pattern| Regex::new(pattern).expect("it is fixed"))
    });
    let clean = NOISE.iter().fold(title.to_owned(), |title, noise| {
        noise.replace_all(&title, " ").into_owned()
    });
    let clean = clean.trim().trim_end_matches([',', '-', '–', '—']).trim();
    if clean.is_empty() {
        title.trim()
    } else {
        clean
    }
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn cleans_titles_but_keeps_versions() {
        let cases = [
            ("Woman (Official Video)", "Woman"),
            ("Stay (feat. Justin Bieber)", "Stay"),
            ("Stay ft. Justin Bieber", "Stay"),
            ("Let Down (Live)", "Let Down (Live)"),
            ("(Official Video)", "(Official Video)"),
        ];
        for (title, clean) in cases {
            assert_eq!(clean_title(title), clean);
        }
    }

    #[test]
    fn reads_the_order_2_x_saved() {
        let saved = json!({ "order": ["genius", "gone", "lrc-red"], "offsetMs": 9000 });
        let settings: Settings = serde_json::from_value(saved).unwrap();
        let settings = settings.complete();
        assert_eq!(settings.order.len(), Source::ALL.len());
        assert_eq!(
            settings.order[..3],
            [Source::Genius, Source::LrcRed, Source::Bini]
        );
        assert_eq!(settings.offset_ms, Settings::MOST_OFFSET);
    }
}
