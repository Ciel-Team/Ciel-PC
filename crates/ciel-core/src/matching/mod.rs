//! Tells whether two catalogues mean the same recording, which of several is the closest,
//! and what to search for. The rules and their weights are 2.x's.

mod romaji;
mod title;

use std::collections::{BTreeMap, BTreeSet};

use title::{ARTIST_SPLIT, BRACKETS, DASH, NO_VOCALS, Title, is_in, words};
pub use title::{fold, normalize};

use crate::model::Track;

const BASE: i32 = 100;
const ARTISTS_ALL: i32 = 25;
const ARTISTS_SOME: i32 = 10;
const ARTISTS_DIFFER: i32 = -30;
const LENGTH_CLOSE: i32 = 40;
const LENGTH_NEAR: i32 = 15;
const ALBUM: i32 = 35;
const EXPLICIT: i32 = 20;
const ASIDE: i32 = 20;

/// Seconds apart.
const CLOSE: f64 = 3.0;
const NEAR: f64 = 30.0;
/// A video may have an intro and an ending of its own.
const VIDEO: f64 = 90.0;
/// So close that other names, such as the composer’s for the singer’s, are believed.
const EXACT: f64 = 2.0;

const ALBUM_NOISE: &str = " album deluxe edition expanded remaster remastered \
    version explicit clean bonus anniversary ";

/// What is known of a recording. A length of nothing is not known.
#[derive(Clone, Debug, Default)]
pub struct Recording {
    pub title: String,
    pub artist: String,
    pub seconds: Option<f64>,
    pub album: Option<String>,
    pub explicit: Option<bool>,
    /// Looking for, or from, a video, whose length says less.
    pub is_video: bool,
}

impl From<&Track> for Recording {
    fn from(track: &Track) -> Self {
        Self {
            title: track.title.clone(),
            artist: track.artist_line(),
            seconds: track.duration_sec,
            album: track.album.as_ref().map(|album| album.name.clone()),
            explicit: Some(track.explicit),
            is_video: false,
        }
    }
}

impl Recording {
    fn apart(&self, found: &Self) -> Option<f64> {
        let known = |one: &Self| one.seconds.filter(|seconds| *seconds > 0.0);
        Some((known(self)? - known(found)?.round()).abs())
    }

    /// What to put to a search box, the best first.
    pub fn queries(&self) -> Vec<String> {
        let title = Title::read(&self.title, &self.artist).to_search();
        if title.is_empty() {
            return Vec::new();
        }
        let artist = normalize(&self.artist);
        let artist = ARTIST_SPLIT
            .split(&artist)
            .next()
            .unwrap_or_default()
            .trim();
        let latin = romaji::romaji(&title);
        let is_plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == ' ';
        let other_script = match latin != title && latin.chars().all(is_plain) {
            true => Some(latin),
            false => script_mates(&self.title)
                .into_iter()
                .flatten()
                .find(|mate| *mate != title),
        };
        let named = (!artist.is_empty()).then(|| format!("{title} {artist}"));
        let asked = named.into_iter().chain([title]).chain(other_script);
        asked.collect()
    }

    /// How sure it is that the found one is this recording; nothing when it isn’t.
    pub fn score(&self, found: &Self) -> Option<i32> {
        let wanted = Title::read(&self.title, &self.artist);
        let got = Title::read(&found.title, &found.artist);
        if wanted.core.is_empty() || got.core.is_empty() || !wanted.is_like(&got) {
            return None;
        }
        // An album can say it is a karaoke one where its songs don’t.
        let album = found.album.as_deref().unwrap_or_default();
        let album = Title::read(album, "").takes.into_iter();
        let told = album.filter(|take| is_in(NO_VOCALS, take) || wanted.takes.contains(take));
        let takes: BTreeSet<String> = got.takes.iter().cloned().chain(told).collect();
        if takes != wanted.takes {
            return None;
        }

        let credited = credit(&self.artist, &found.artist);
        let apart = self.apart(found);
        let length = match apart {
            None => 0,
            Some(apart) if apart <= CLOSE => LENGTH_CLOSE,
            Some(apart) if apart <= NEAR => LENGTH_NEAR,
            Some(apart) if apart <= VIDEO && credited.is_some() => 0,
            Some(_) => return None,
        };
        let exact = !self.is_video && apart.is_some_and(|apart| apart <= EXACT);
        let artist = credited.or(exact.then_some(ARTISTS_DIFFER))?;
        let explicit = match (self.explicit, found.explicit) {
            (Some(wanted), Some(got)) if wanted != got => return None,
            (Some(_), Some(_)) => EXPLICIT,
            _ => 0,
        };
        let same_album = album_key(self).is_some_and(|key| album_key(found) == Some(key));
        let same_aside = wanted.aside.iter().any(|word| got.aside.contains(word));
        let album = if same_album { ALBUM } else { 0 };
        let aside = if same_aside { ASIDE } else { 0 };
        Some(BASE + artist + length + album + explicit + aside)
    }

    /// The same recordings, the surest first. One whose artist is named goes before one
    /// that only has the length right.
    pub fn ranked<T>(&self, found: Vec<T>, read: impl Fn(&T) -> Self) -> Vec<T> {
        let scored = found.into_iter().filter_map(|one| {
            let other = read(&one);
            let score = self.score(&other)?;
            Some((credit(&self.artist, &other.artist).is_some(), score, one))
        });
        let mut scored: Vec<_> = scored.collect();
        if scored.iter().any(|(credited, ..)| *credited) {
            scored.retain(|(credited, ..)| *credited);
        }
        scored.sort_by_key(|(_, score, _)| -score);
        scored.into_iter().map(|(.., one)| one).collect()
    }

    pub fn best(&self, found: Vec<Track>) -> Option<Track> {
        let ranked = self.ranked(found, |track| track.into());
        ranked.into_iter().next()
    }
}

pub fn shares_artist(wanted: &str, got: &str) -> bool {
    let (wanted, got) = (artists(wanted), artists(got));
    let within = |long: &[String], short: &[String]| long.windows(short.len()).any(|w| w == short);
    wanted
        .values()
        .any(|a| got.values().any(|b| within(a, b) || within(b, a)))
}

/// The artists, each as their words: "Queen" is not in "Queens of the Stone Age".
fn artists(credit: &str) -> BTreeMap<String, Vec<String>> {
    let credit = fold(&normalize(credit));
    let names = ARTIST_SPLIT.split(&credit).filter_map(|name| {
        let words: Vec<String> = words(name).filter(|w| w.chars().count() > 1).collect();
        (!words.is_empty()).then(|| (words.join(" "), words))
    });
    names.collect()
}

fn credit(wanted: &str, got: &str) -> Option<i32> {
    let (a, b) = (artists(wanted), artists(got));
    match () {
        () if a.is_empty() || b.is_empty() => Some(0),
        () if a == b => Some(ARTISTS_ALL),
        () => shares_artist(wanted, got).then_some(ARTISTS_SOME),
    }
}

fn album_key(one: &Recording) -> Option<String> {
    let mut album = normalize(one.album.as_deref()?);
    for _ in 0..3 {
        album = BRACKETS.replace_all(&album, " ").into_owned();
    }
    let words = words(&album).filter(|word| !is_in(ALBUM_NOISE, word));
    Some(words.collect::<String>()).filter(|key| !key.is_empty())
}

/// The two halves of a title written in both scripts: "コイコガレ - koikogare".
fn script_mates(title: &str) -> Option<[String; 2]> {
    let title = normalize(title);
    let dash = DASH.find(&title)?;
    let read = |part: &str| Title::read(part, "").to_search();
    let (head, tail) = (read(&title[..dash.start()]), read(&title[dash.end()..]));
    let same = romaji::romaji(&head) == tail || romaji::romaji(&tail) == head;
    (same && head != tail && !head.is_empty()).then_some([head, tail])
}

#[cfg(test)]
mod tests;
