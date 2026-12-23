//! Finds the right moving cover. A search returns a wrong but plausible album for almost
//! anything, and a wrong clip is worse than none. The scoring weights are from version 2.

use std::sync::LazyLock;

use anyhow::{Context, Result, ensure};
use icu_normalizer::DecomposingNormalizerBorrowed;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

/// An exact artist and title make 25.
const LEAST: i32 = 12;
const EDITIONS: [&str; 8] = [
    "deluxe",
    "expanded",
    "remastered",
    "remix",
    "version",
    "edit",
    "mix",
    "bonus",
];
/// Apple's own playlists have moving covers too, which are not the song's.
const COMPILATIONS: [&str; 8] = [
    "playlist",
    "set list",
    "essentials",
    "dj mix",
    "mixed",
    "apple music",
    "today's hits",
    "session",
];
/// The square one fills a cover; the tall one is the same clip for a phone.
const SHAPES: [&str; 5] = [
    "motionDetailSquare",
    "motionSquareVideo1x1",
    "motionDetailRaw",
    "motionDetailTall",
    "motionTallVideo3x4",
];

static SPLIT: LazyLock<Regex> = LazyLock::new(|| {
    let pattern = r"(?i)\s*,\s*|\s*&\s*|\s+[×x]\s+|\bfeat\.?\b|\bft\.?\b|\bfeaturing\b|\bwith\b";
    Regex::new(pattern).expect("it is fixed")
});

/// Two addresses of one clip; the second is for when the first won't load.
#[derive(Clone, Debug, PartialEq)]
pub struct Motion {
    pub url: String,
    pub spare: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    #[default]
    Auto,
    High,
    Low,
}

#[derive(Debug, PartialEq)]
pub(super) struct Variant {
    width: u32,
    bits: u64,
    pub url: String,
}

/// What is being looked for; for an album its name is the title too.
pub(super) struct Wanted<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub album: &'a str,
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn plain(text: &str) -> String {
    let apart = DecomposingNormalizerBorrowed::new_nfd().normalize(text);
    let kept = apart
        .chars()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c));
    let kept = kept.flat_map(char::to_lowercase);
    let kept: String = kept
        .map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' })
        .collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn artists(credit: &str) -> Vec<String> {
    let names = SPLIT.split(credit).map(plain);
    names.filter(|name| !name.is_empty()).collect()
}

pub(super) fn is_compilation(name: &Value) -> bool {
    let name = text(name).to_lowercase();
    COMPILATIONS.iter().any(|mark| name.contains(mark))
}

/// The album a song is on, from its relations or from the end of its address.
pub(super) fn album_id(song: &Value) -> Option<&str> {
    let related = song["relationships"]["albums"]["data"][0]["id"].as_str();
    let address = || {
        let address = song["attributes"]["url"].as_str()?;
        let album = address.split_once("/album/")?.1.split('?').next()?;
        album.rsplit('/').next()
    };
    let id = related.or_else(address)?;
    (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())).then_some(id)
}

impl Motion {
    pub(super) fn read(video: &Value) -> Option<Self> {
        Self::first(video, &SHAPES)
    }

    /// The first two of these shapes there are.
    pub(super) fn first(video: &Value, shapes: &[&str]) -> Option<Self> {
        let address = |shape: &&str| {
            let names = ["video", "videoUrl", "hlsUrl", "url"];
            let found = names.iter().find_map(|name| video[*shape][*name].as_str());
            found
                .filter(|url| url.starts_with("http"))
                .map(str::to_owned)
        };
        let mut found = shapes.iter().filter_map(address);
        let url = found.next()?;
        let spare = found.find(|other| *other != url);
        Some(Self { url, spare })
    }
}

impl Wanted<'_> {
    /// Everything known, or an artist's whole catalogue would come.
    pub fn term(&self) -> String {
        let title = self.title.to_lowercase();
        let named = |part: &str| title.contains(&part.to_lowercase());
        let parts = [
            Some(self.artist).filter(|artist| !named(artist)),
            Some(self.title),
            Some(self.album).filter(|album| !named(album)),
        ];
        parts.into_iter().flatten().collect::<Vec<_>>().join(" ")
    }

    fn score(&self, hit: &Value, is_album: bool) -> Option<i32> {
        let about = &hit["attributes"];
        let album = &about[if is_album { "name" } else { "albumName" }];
        if is_compilation(&about["name"]) || is_compilation(album) {
            return None;
        }
        // Someone else's clip is never right, however well its title reads.
        let (wanted, credited) = (artists(self.artist), artists(text(&about["artistName"])));
        if wanted.is_empty() || !wanted.iter().all(|one| credited.contains(one)) {
            return None;
        }
        let compare = |a: &str, b: &str, same, near, other| match (plain(a), plain(b)) {
            (a, b) if a == b => same,
            (a, b) if a.contains(&b) || b.contains(&a) => near,
            _ => other,
        };
        let name = text(&about["name"]);
        let mut score = 10 + compare(self.title, name, 15, 7, -10);
        let album = text(album);
        if !self.album.is_empty() && !album.is_empty() {
            score += compare(self.album, album, 20, 10, 0);
        }
        // A different master often has a different clip.
        let (title, name) = (self.title.to_lowercase(), name.to_lowercase());
        for edition in EDITIONS.iter().filter(|edition| name.contains(*edition)) {
            score += if title.contains(edition) { 5 } else { -3 };
        }
        (score >= LEAST).then_some(score)
    }

    pub fn ranked<'a>(&self, hits: &'a Value, is_album: bool) -> Vec<&'a Value> {
        let hits = hits.as_array().into_iter().flatten();
        let mut scored: Vec<_> = hits
            .filter_map(|hit| Some((self.score(hit, is_album)?, hit)))
            .collect();
        scored.sort_by_key(|(score, _)| -score);
        scored.into_iter().map(|(_, hit)| hit).collect()
    }

    /// A result matches when the title and artists are the same, and the album too if
    /// both sides know it.
    pub fn is(&self, about: &Value, album: &Value) -> bool {
        let found = artists(text(&about["artistName"]));
        let wanted = artists(self.artist);
        let album = plain(text(album));
        let known = !album.is_empty() && !self.album.trim().is_empty();
        plain(text(&about["name"])) == plain(self.title)
            && !wanted.is_empty()
            && wanted.iter().all(|one| found.contains(one))
            && (!known || album == plain(self.album))
    }
}

impl Quality {
    /// shortcut: Auto takes the smallest file that is still sharp at Ciel's cover size,
    /// instead of measuring the connection. Measure it if slow connections have trouble.
    pub(super) fn choose(self, sizes: &[Variant]) -> Option<&Variant> {
        const SHARP: u32 = 900;
        let weight = |one: &&Variant| one.bits;
        let best = || sizes.iter().max_by_key(|one| (one.width, one.bits));
        match self {
            Self::High => best(),
            Self::Low => sizes.iter().min_by_key(weight),
            Self::Auto => {
                let sharp = sizes.iter().filter(|one| one.width >= SHARP);
                sharp.min_by_key(weight).or_else(best)
            }
        }
    }
}

/// The sizes a clip comes in, leaving out H.265, which Windows only plays with an add-on.
pub(super) fn variants(base: &str, list: &str) -> Result<Vec<Variant>> {
    let base = Url::parse(base)?;
    let rows: Vec<&str> = list.lines().collect();
    let mut found = Vec::new();
    for pair in rows.windows(2) {
        let about = pair[0].strip_prefix("#EXT-X-STREAM-INF:");
        let Some(about) = about.filter(|about| about.contains("avc1")) else {
            continue;
        };
        let value = |name: &str| {
            let from = about.find(name)? + name.len();
            about[from..].split(',').next()
        };
        let width = value(",RESOLUTION=").and_then(|size| size.split('x').next()?.parse().ok());
        let bits = value(",BANDWIDTH=").and_then(|bits| bits.parse().ok());
        found.push(Variant {
            width: width.unwrap_or_default(),
            bits: bits.unwrap_or_default(),
            url: base.join(pair[1])?.into(),
        });
    }
    Ok(found)
}

/// The one file that holds all of a clip's parts.
pub(super) fn file(base: &str, list: &str) -> Result<String> {
    let (_, rest) = list
        .split_once("#EXT-X-MAP:URI=\"")
        .context("the clip has no beginning")?;
    let name = rest.split('"').next().unwrap_or_default();
    let mut parts = list
        .lines()
        .filter(|row| !row.is_empty() && !row.starts_with('#'));
    ensure!(
        parts.all(|part| part == name),
        "the clip is in several files"
    );
    Ok(Url::parse(base)?.join(name)?.into())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn song(name: &str, artist: &str, album: &str) -> Value {
        json!({ "attributes": { "name": name, "artistName": artist, "albumName": album } })
    }

    const HERO: Wanted = Wanted {
        title: "Anti-Hero",
        artist: "Taylor Swift",
        album: "Midnights",
    };

    #[test]
    fn reads_names_whoever_wrote_them() {
        let crazy = "Beyoncé - CRAZY IN LOVE (feat. JAY-Z)";
        assert_eq!(plain(crazy), "beyonce crazy in love feat jay z");
        assert_eq!(
            artists("Anuv Jain, AP Dhillon"),
            ["anuv jain", "ap dhillon"]
        );
        assert_eq!(
            artists("Calvin Harris feat. Rihanna"),
            ["calvin harris", "rihanna"]
        );
        assert_eq!(artists("A x B & C"), ["a", "b", "c"]);
        assert_eq!(HERO.term(), "Taylor Swift Anti-Hero Midnights");
    }

    #[test]
    fn the_right_song_comes_first_and_others_are_turned_away() {
        let hits = json!([
            song("Lavender Haze", "Taylor Swift", "Midnights"),
            song("Anti-Hero", "Taylor Swift", "Midnights"),
            song("Anti-Hero", "Somebody Else", "Midnights"),
            song("Anti-Hero", "Taylor Swift", "Today's Hits"),
        ]);
        let found = HERO.ranked(&hits, false);
        assert_eq!(found, [&hits[1], &hits[0]]);
        let is = |hit: &Value| HERO.is(&hit["attributes"], &hit["attributes"]["albumName"]);
        assert!(is(found[0]) && !is(found[1]));

        let album = Wanted {
            title: "Midnights",
            ..HERO
        };
        let deluxe = song("Midnights (The Til Dawn Edition)", "Taylor Swift", "");
        let hits = json!([deluxe, song("Midnights", "Taylor Swift", "")]);
        assert_eq!(album.ranked(&hits, true)[0], &hits[1]);
    }

    #[test]
    fn the_album_counts_only_when_both_know_it() {
        let found = song("Afsos", "Anuv Jain, AP Dhillon", "Afsos - Single");
        let is = |title, artist, album| {
            let wanted = Wanted {
                title,
                artist,
                album,
            };
            wanted.is(&found["attributes"], &found["attributes"]["albumName"])
        };
        assert!(is("Afsos", "Anuv Jain, AP Dhillon", ""));
        assert!(!is("Afsos", "Anuv Jain", "Something Else"));
        assert!(!is("Husn", "Anuv Jain", ""));
    }

    #[test]
    fn finds_the_clip_and_the_album() {
        let video = |url: &str| json!({ "video": url });
        let motion = Motion::read(&json!({
            "motionDetailTall": video("https://a/tall.m3u8"),
            "motionDetailSquare": video("https://a/square.m3u8"),
        }));
        let motion = motion.unwrap();
        assert_eq!(motion.url, "https://a/square.m3u8");
        assert_eq!(motion.spare.as_deref(), Some("https://a/tall.m3u8"));
        assert_eq!(Motion::read(&json!({})), None);

        let related = |id| json!({ "relationships": { "albums": { "data": [{ "id": id }] } } });
        assert_eq!(album_id(&related("1649434004")), Some("1649434004"));
        assert_eq!(album_id(&related("pl.123")), None);
        let address = "https://music.apple.com/us/album/midnights/1649434004?i=1649434012";
        let song = json!({ "attributes": { "url": address } });
        assert_eq!(album_id(&song), Some("1649434004"));
    }

    #[test]
    fn picks_a_size_windows_can_play() {
        let mut list = String::new();
        for codec in ["avc1.64001f", "hvc1.2"] {
            for (width, bits) in [(486, 5), (1080, 80), (960, 32), (960, 43), (360, 2)] {
                let size =
                    format!("BANDWIDTH={bits},CODECS=\"{codec}\",RESOLUTION={width}x{width}");
                list += &format!("#EXT-X-STREAM-INF:AVERAGE-BANDWIDTH=1,{size},A=B\n");
                list += &format!("{width}-{bits}.m3u8\n");
            }
        }
        let sizes = variants("https://a/b/c.m3u8", &list).unwrap();
        assert_eq!(sizes.len(), 5);
        let chosen = |quality: Quality| quality.choose(&sizes).unwrap().url.as_str();
        assert_eq!(chosen(Quality::Auto), "https://a/b/960-32.m3u8");
        assert_eq!(chosen(Quality::High), "https://a/b/1080-80.m3u8");
        assert_eq!(chosen(Quality::Low), "https://a/b/360-2.m3u8");

        let base = "https://a/b/c.m3u8";
        let parts = "#EXT-X-MAP:URI=\"x-.mp4\",BYTERANGE=\"898@0\"\n#EXTINF:2,\nx-.mp4\n";
        assert_eq!(file(base, parts).unwrap(), "https://a/b/x-.mp4");
        assert!(file(base, &format!("{parts}y.mp4\n")).is_err());
    }
}
