//! The list of songs YouTube Music shows beside the one it plays.

use serde_json::Value;

use super::{
    items::{linked, video_type},
    read::{artwork, find, is_explicit, list, raw_text, seconds, string, text},
};
use crate::model::{Candidate, Radio, Track};

/// The songs YouTube Music would play after `seed`.
pub fn radio(seed: &str, reply: &Value) -> Radio {
    let rows = rows(reply);
    let mut cuts = rows.iter().flat_map(cuts);
    let seed_is_video = cuts
        .find(|cut| cut["videoId"] == seed)
        .is_some_and(is_music_video);
    let candidates = rows
        .iter()
        .filter_map(|row| candidate(row, seed_is_video))
        .filter(|c| !super::items::ai_hidden(&c.track));
    Radio {
        candidates: candidates.collect(),
        seed_is_video,
    }
}

pub(super) fn rows(reply: &Value) -> &[Value] {
    list(&find(&reply["contents"], "playlistPanelRenderer")["contents"])
}

/// A row's versions: most pair the song with its music video.
pub(super) fn cuts(row: &Value) -> Vec<&Value> {
    let pair = &row["playlistPanelVideoWrapperRenderer"];
    let others = list(&pair["counterpart"]).iter();
    [row, &pair["primaryRenderer"]]
        .into_iter()
        .chain(others.map(|other| &other["counterpartRenderer"]))
        .filter_map(|holder| holder.get("playlistPanelVideoRenderer"))
        .collect()
}

pub(super) fn is_music_video(cut: &Value) -> bool {
    match video_type(&cut["navigationEndpoint"]) {
        Some(kind) => kind != "MUSIC_VIDEO_TYPE_ATV",
        None => linked(&cut["longBylineText"], "MPR").is_empty(),
    }
}

fn candidate(row: &Value, want_video: bool) -> Option<Candidate> {
    let cuts = cuts(row);
    let wanted = cuts.iter().find(|cut| is_music_video(cut) == want_video);
    let cut = wanted.or(cuts.first())?;
    Some(Candidate {
        track: cut_track(cut)?,
        is_video: is_music_video(cut),
    })
}

pub(super) fn cut_track(cut: &Value) -> Option<Track> {
    Some(Track {
        video_id: string(&cut["videoId"])?,
        title: raw_text(&cut["title"]),
        artists: linked(&cut["longBylineText"], "UC"),
        album: linked(&cut["longBylineText"], "MPR").into_iter().next(),
        duration_sec: seconds(&text(&cut["lengthText"])),
        explicit: is_explicit(&cut["badges"]),
        thumbnail: artwork(cut),
        ..Default::default()
    })
}

/// One song of a queue, with its links.
pub fn watched(id: &str, reply: &Value) -> Option<Track> {
    let mut cuts = rows(reply).iter().flat_map(cuts);
    cut_track(cuts.find(|cut| cut["videoId"] == id)?)
}
