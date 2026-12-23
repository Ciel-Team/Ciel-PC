//! Finds another copy of a song on an add-on, matched by title, artist and length,
//! preferring lossless.

use std::{
    cmp::Reverse,
    sync::{Arc, mpsc},
    thread,
};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Addon, Addons, File, Format, MARK, filled, format::says_lossless, text};
use crate::matching::{Recording, shares_artist};

/// Search results checked per query, and results opened per add-on.
const CANDIDATES: usize = 15;
const ATTEMPTS: usize = 3;
/// Songs whose lengths differ by less than this are the same recording.
const SAME_RECORDING: f64 = 3.0;

/// The user's choices, in version 2's saved format.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Choices {
    pub play_from_addons: bool,
    /// Wait for the add-ons before a song starts.
    pub direct_source_stream: bool,
    pub length_slack_sec: f64,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            play_from_addons: true,
            direct_source_stream: false,
            length_slack_sec: 5.0,
        }
    }
}

/// An add-on's copy of a song, opened.
pub struct Found {
    /// The add-on's id for it, as a queued song carries one.
    pub key: String,
    /// The add-on's name.
    pub from: String,
    pub file: File,
    pub format: Format,
    pub seconds: Option<f64>,
    /// Lossy, so another add-on may still have better.
    below: bool,
}

fn seconds(row: &Value) -> Option<f64> {
    text(&row["duration"]).parse().ok().filter(|s| *s > 0.0)
}

fn recording(row: &Value) -> Recording {
    Recording {
        title: text(&row["title"]),
        artist: text(&row["artist"]),
        seconds: seconds(row),
        album: filled(&row["album"]),
        explicit: None,
        is_video: false,
    }
}

/// Spatial versions last; otherwise hi-res first, then lossless, then the rest.
fn rank(row: &Value) -> i8 {
    let label = format!("{} {}", text(&row["audioQuality"]), text(&row["format"]));
    let lower = label.to_lowercase();
    if row["atmos"] == true || lower.contains("atmos") {
        return -1;
    }
    let hi_res = ["hi-res", "hi_res", "hires", "24-bit", "24bit"];
    match says_lossless(&label) {
        false => 0,
        true if hi_res.iter().any(|hint| lower.contains(hint)) => 2,
        true => 1,
    }
}

impl Addons {
    fn copy_from(&self, addon: &Addon, wanted: &Recording, slack: f64) -> Option<Found> {
        let within = |row: &Value, slack: f64| {
            let apart = seconds(row).zip(wanted.seconds);
            apart.is_some_and(|(found, wanted)| (found - wanted.round()).abs() <= slack)
        };
        for query in wanted.queries() {
            let rows = self.rows(addon, &query).ok()?;
            let usable = rows
                .into_iter()
                .filter(|row| filled(&row["id"]).is_some() && filled(&row["title"]).is_some())
                .take(CANDIDATES)
                .collect();
            let mut matches = wanted.ranked(usable, recording);
            if !wanted.artist.is_empty() {
                matches.retain(|row| shares_artist(&wanted.artist, &text(&row["artist"])));
            }
            if wanted.seconds.is_some() {
                matches.retain(|row| within(row, slack));
            }
            if matches.is_empty() {
                continue;
            }
            let near = SAME_RECORDING.max(if wanted.seconds.is_some() { slack } else { 0.0 });
            if matches.iter().any(|row| within(row, near)) {
                matches.retain(|row| within(row, near));
            }
            matches.sort_by_key(|row| Reverse(rank(row)));
            let mut floor: Option<Found> = None;
            for row in matches.into_iter().take(ATTEMPTS) {
                let key = format!("{MARK}{}::{}", addon.id, text(&row["id"]));
                let Ok((file, format)) = self.stream(addon, &key) else {
                    continue;
                };
                if format.atmos {
                    continue;
                }
                // Stop looking once a result is lossless, or nothing says it is not.
                let good = format.lossless() == Some(true)
                    || (format.lossless().is_none() && format.kbps.is_none());
                let found = Found {
                    key,
                    from: addon.name(),
                    file,
                    format,
                    seconds: seconds(&row),
                    below: !good,
                };
                if good {
                    return Some(found);
                }
                if floor
                    .as_ref()
                    .is_none_or(|f| found.format.better(&f.format))
                {
                    floor = Some(found);
                }
            }
            return floor;
        }
        None
    }

    /// The best copy the add-ons offer, if any. All are asked at once, and the first good
    /// answer in list order wins.
    pub fn copy_of(
        self: &Arc<Self>,
        addons: &[Addon],
        wanted: &Recording,
        slack: f64,
    ) -> Option<Found> {
        let (say, answers) = mpsc::channel();
        for (at, addon) in addons.iter().cloned().enumerate() {
            let (asked, wanted, say) = (self.clone(), wanted.clone(), say.clone());
            thread::spawn(move || {
                let _ = say.send((at, asked.copy_from(&addon, &wanted, slack)));
            });
        }
        drop(say);
        let mut got: Vec<Option<Option<Found>>> = addons.iter().map(|_| None).collect();
        for (at, found) in answers {
            got[at] = Some(found);
            let answered = got.iter().map_while(Option::as_ref);
            let good = answered
                .map(|one| one.as_ref().is_some_and(|found| !found.below))
                .position(|good| good);
            if let Some(at) = good {
                return got.swap_remove(at).flatten();
            }
        }
        let floors = got.into_iter().flatten().flatten();
        floors.reduce(|best, one| match one.format.better(&best.format) {
            true => one,
            false => best,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn hi_res_goes_first_and_atmos_last() {
        let row = |quality: &str| rank(&json!({ "audioQuality": quality }));
        assert!(row("24-bit FLAC") > row("FLAC"));
        assert!(row("FLAC") > row("320 kbps MP3"));
        assert!(row("320 kbps MP3") > row("Dolby Atmos"));
    }
}
