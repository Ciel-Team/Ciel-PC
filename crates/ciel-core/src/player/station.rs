//! Picks which of a radio's songs to add: nothing twice, and no artist too often.

use std::{
    collections::{BTreeSet, HashMap},
    sync::LazyLock,
};

use regex::Regex;

use crate::model::{Candidate, Track};

/// The most songs by one artist in a batch, and by the artist the radio started from.
const PER_ARTIST: usize = 2;
const PER_SEED_ARTIST: usize = 4;

fn pattern(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a fixed pattern")
}

static NOISE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(concat!(
        r"\((?:official|lyric|lyrics|lyrical|audio|video|visuali[sz]er|full song|hd|4k)[^)]*\)",
        r"|\(from[^)]*\)|\[[^\]]*\]",
        r"|\b(?:official (?:video|audio|music video)|lyrical video|full video|4k video)\b",
    ))
});
static TOPIC: LazyLock<Regex> = LazyLock::new(|| pattern(r"\s*-\s*topic\b"));
static NOT_WORDS: LazyLock<Regex> = LazyLock::new(|| pattern(r"[^\p{L}\p{N}]+"));
static BETWEEN_ARTISTS: LazyLock<Regex> =
    LazyLock::new(|| pattern(r",|&|·|•|;| feat| ft\.| ft | x | with "));

fn words(text: &str) -> String {
    NOT_WORDS.replace_all(text, " ").trim().to_owned()
}

/// `Kesariya (From "Brahmastra") | Official Video` and `Kesariya` are one recording.
/// A remix or a cover stays its own.
fn plain_title(title: &str) -> String {
    let lower = title.to_lowercase();
    let start = lower.split(" | ").next().unwrap_or_default();
    words(&NOISE.replace_all(start, " "))
}

fn artists(track: &Track) -> BTreeSet<String> {
    let line = track.artist_line().to_lowercase();
    let line = TOPIC.replace_all(&line, " ").into_owned();
    let names = BETWEEN_ARTISTS.split(&line).map(words);
    names.filter(|name| !name.is_empty()).collect()
}

/// A song and its music video have different ids, so this compares the title and the artists.
pub fn is_same_recording(a: &Track, b: &Track) -> bool {
    if a.video_id == b.video_id {
        return true;
    }
    let title = plain_title(&a.title);
    if title.is_empty() || title != plain_title(&b.title) {
        return false;
    }
    let (a, b) = (artists(a), artists(b));
    a.is_empty() || b.is_empty() || !a.is_disjoint(&b)
}

/// At most `limit` songs to play after `queued`. A radio started from a music video
/// stays with videos, any other with songs, unless it has nothing else.
pub fn extend<'a>(
    queued: impl IntoIterator<Item = &'a Track>,
    candidates: &[Candidate],
    limit: usize,
    videos: bool,
    seed: &Track,
) -> Vec<Track> {
    let queued: Vec<&Track> = queued.into_iter().collect();
    let is_new = |track: &Track| !queued.iter().any(|known| is_same_recording(known, track));
    let mut new: Vec<&Candidate> = candidates.iter().filter(|c| is_new(&c.track)).collect();
    if new.iter().any(|c| c.is_video == videos) {
        new.retain(|c| c.is_video == videos);
    }
    let seed_artists = artists(seed);
    let mut played: HashMap<String, usize> = HashMap::new();
    let mut added: Vec<Track> = Vec::new();
    for Candidate { track, .. } in new {
        if added.len() >= limit {
            break;
        }
        if added.iter().any(|known| is_same_recording(known, track)) {
            continue;
        }
        let artists = artists(track);
        if let Some(artist) = artists.first() {
            let most = match artists.is_disjoint(&seed_artists) {
                true => PER_ARTIST,
                false => PER_SEED_ARTIST,
            };
            let count = played.entry(artist.clone()).or_default();
            if *count >= most {
                continue;
            }
            *count += 1;
        }
        added.push(track.clone());
    }
    added
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Named;

    fn track(id: &str, title: &str, artist: &str) -> Track {
        Track {
            video_id: id.into(),
            title: title.into(),
            artists: vec![Named {
                name: artist.into(),
                id: None,
            }],
            ..Default::default()
        }
    }

    fn one(is_video: bool, id: &str, title: &str, artist: &str) -> Candidate {
        Candidate {
            track: track(id, title, artist),
            is_video,
        }
    }

    fn many(count: usize, artist: &str) -> Vec<Candidate> {
        let song = |n| one(false, &format!("v{n}"), &format!("Song {n}"), artist);
        (0..count).map(song).collect()
    }

    #[track_caller]
    fn adds(queued: &[Track], candidates: &[Candidate], videos: bool, expected: &[&str]) {
        let seed = queued.first().cloned().unwrap_or_default();
        let added = extend(queued, candidates, 10, videos, &seed);
        let ids: Vec<&str> = added.iter().map(|t| t.video_id.as_str()).collect();
        assert_eq!(ids, expected);
    }

    // The cases are 2.x's own, from queue.test.ts.
    #[test]
    fn knows_the_same_recording() {
        let same = |a: (&str, &str), b: (&str, &str)| {
            is_same_recording(&track("a", a.0, a.1), &track("b", b.0, b.1))
        };
        let arijit = "Arijit Singh";
        let plain = ("Kesariya", arijit);
        assert!(same(plain, ("Kesariya (Official Video)", arijit)));
        assert!(same(
            plain,
            ("Kesariya | Official Video", "Arijit Singh, Pritam")
        ));
        assert!(!same(plain, ("Kesariya (Remix)", arijit)));
        assert!(!same(
            ("Perfect", "Ed Sheeran"),
            ("Perfect", "One Direction")
        ));
        assert!(same(
            ("Kalank (Duet)", "Pritam, Arijit Singh & Shilpa Rao"),
            ("Kalank (Duet)", "Shilpa Rao, Arijit Singh, & Pritam"),
        ));
        assert!(same(plain, ("Kesariya", "Arijit Singh - Topic")));
        assert!(same(plain, ("Kesariya", "Pritam feat. Arijit Singh")));
    }

    #[test]
    fn prefers_songs_but_falls_back_to_videos() {
        let mix = [
            one(false, "a", "Dildaara (Stand By Me)", "Vishal-Shekhar"),
            one(
                true,
                "b",
                "Lyrical Video: Dildara Song",
                "Shafqat Amanat Ali",
            ),
            one(false, "c", "Sajni", "Arijit Singh"),
        ];
        adds(&[], &mix, false, &["a", "c"]);
        adds(&[], &mix, true, &["b"]);
        adds(&[], &mix[1..2], false, &["b"]);
    }

    #[test]
    fn leaves_out_what_is_already_queued() {
        let seed = track("a", "Kesariya", "Arijit Singh");
        let mix = [
            one(false, "a", "Kesariya", "Arijit Singh"),
            one(false, "x", "Kesariya (Official Video)", "Arijit Singh"),
            one(true, "b", "Another song", "Arijit Singh"),
        ];
        adds(&[seed], &mix, false, &["b"]);
    }

    #[test]
    fn no_artist_takes_over() {
        let queued = [track("s", "Seed", "Diljit Dosanjh")];
        adds(&queued, &many(6, "Badshah"), false, &["v0", "v1"]);
        let own = many(8, "Diljit Dosanjh");
        adds(&queued, &own, false, &["v0", "v1", "v2", "v3"]);
        let reordered = [
            one(false, "1", "One", "Pritam, Arijit Singh"),
            one(false, "2", "Two", "Arijit Singh, Pritam"),
            one(false, "3", "Three", "Pritam & Arijit Singh"),
        ];
        adds(&queued, &reordered, false, &["1", "2"]);
    }
}
