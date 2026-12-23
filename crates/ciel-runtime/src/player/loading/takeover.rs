//! Plays a YouTube Music song from an add-on's copy when there is one. The search starts
//! with the song, and the copy is swapped in mid-song if it arrives late and is clearly
//! better.

use std::{
    sync::mpsc::{self, Sender},
    thread,
    time::Duration,
};

use anyhow::Result;
use ciel_core::{addons::Found, matching::Recording, model::Track};

use super::{Loaded, Order, heard, open_addon, open_copy, youtube};
use crate::{online::Online, player::tracklog};

/// How long Direct Source Stream waits for the add-ons.
const LOOKUP: Duration = Duration::from_secs(15);
/// Further apart than this, the catalogue's length is believed over the stream's.
const SEVERE: f64 = 30.0;

/// Opens an add-on's copy, and remembers that the song plays from it.
fn take(online: &Online, id: &str, copy: Found, from: f64) -> Option<Loaded> {
    match open_copy(copy.file, &copy.from, from) {
        Ok(song) => {
            let about = &song.about;
            tracklog::note(id, 'I', format_args!("{} has it: {about}", copy.from));
            online.take(id, Some(copy.key));
            Some(song)
        }
        Err(problem) => {
            tracklog::note(id, 'W', format_args!("{}: {problem:#}", copy.from));
            None
        }
    }
}

/// "opus · 48 kHz · 160 kbps · …" says 160.
fn kbps(about: &str) -> Option<f64> {
    let mut parts = about.split(" · ");
    parts.find_map(|part| part.strip_suffix(" kbps")?.parse().ok())
}

/// Whether a copy runs as long as what it would replace mid-song.
fn same_length(copy: Option<f64>, listed: Option<f64>, playing: f64, slack: f64) -> bool {
    let playing = (playing > 0.0).then(|| playing.round());
    let wanted = match listed.zip(playing) {
        Some((listed, playing)) if (listed - playing).abs() > SEVERE => Some(listed),
        _ => playing.or(listed),
    };
    copy.zip(wanted)
        .is_some_and(|(copy, wanted)| (copy - wanted).abs() <= slack)
}

pub(super) fn youtube_or_addon(
    online: &Online,
    orders: &Sender<Order>,
    ticket: u64,
    track: &Track,
    from: f64,
) {
    let id = track.video_id.as_str();
    let send = |song: Result<Loaded>| {
        let _ = orders.send(Order::Loaded(ticket, heard(id, song)));
    };
    let Some((addons, choices)) = online.takeover(id) else {
        return send(youtube(online, id, from));
    };
    if let Some(key) = online.taken(id)
        && let Ok(song) = open_addon(online, &key, from)
    {
        return send(Ok(song));
    }
    let _look = online.looking(id);
    let (say, found) = mpsc::channel();
    let (servers, wanted) = (online.servers.clone(), Recording::from(track));
    let slack = choices.length_slack_sec;
    thread::spawn(move || {
        let _ = say.send(servers.copy_of(&addons, &wanted, slack));
    });
    if choices.direct_source_stream {
        match found.recv_timeout(LOOKUP) {
            Ok(Some(copy)) => {
                if let Some(song) = take(online, id, copy, from) {
                    return send(Ok(song));
                }
            }
            Ok(None) => return send(youtube(online, id, from)),
            Err(_) => tracklog::note(
                id,
                'W',
                format_args!("No add-on answered in time; starting on YouTube"),
            ),
        }
    }
    let late = |from: f64| found.recv().ok().flatten().map(|copy: Found| (copy, from));
    match youtube(online, id, from) {
        // What YouTube won't play an add-on may still have.
        Err(problem) => match late(from).and_then(|(copy, from)| take(online, id, copy, from)) {
            Some(song) => send(Ok(song)),
            None => send(Err(problem)),
        },
        Ok(song) => {
            let (playing_at, seconds) = (kbps(&song.about), song.seconds);
            send(Ok(song));
            let Some((copy, _)) = late(0.0) else {
                return;
            };
            if copy.format.worth_swapping(playing_at)
                && same_length(copy.seconds, track.duration_sec, seconds, slack)
                && let Some(better) = take(online, id, copy, 0.0)
            {
                let _ = orders.send(Order::Better(id.to_owned(), Box::new(better)));
            }
        }
    }
}

/// "Upgrade Quality": looks for a better copy than what is playing, and sends it to the
/// player. False when there is none. Takes as long as the add-ons.
pub fn look_again(
    online: &Online,
    orders: &Sender<Order>,
    track: &Track,
    playing: Option<&str>,
    seconds: f64,
) -> bool {
    let id = track.video_id.as_str();
    online.set_original(id, false);
    let _look = online.looking(id);
    let found = better_copy(online, orders, track, playing, seconds);
    if !found {
        online.note_nothing_better(id);
    }
    found
}

fn better_copy(
    online: &Online,
    orders: &Sender<Order>,
    track: &Track,
    playing: Option<&str>,
    seconds: f64,
) -> bool {
    let id = track.video_id.as_str();
    let Some((addons, choices)) = online.takeover(id) else {
        return false;
    };
    let slack = choices.length_slack_sec;
    let wanted = Recording::from(track);
    let Some(copy) = online.servers.copy_of(&addons, &wanted, slack) else {
        return false;
    };
    if !copy.format.worth_swapping(playing.and_then(kbps))
        || !same_length(copy.seconds, track.duration_sec, seconds, slack)
    {
        return false;
    }
    let Some(better) = take(online, id, copy, 0.0) else {
        return false;
    };
    orders
        .send(Order::Better(id.to_owned(), Box::new(better)))
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swaps_only_for_the_same_length() {
        assert_eq!(kbps("opus · 48 kHz · 160 kbps · Stereo"), Some(160.0));
        assert!(same_length(Some(200.0), Some(198.0), 201.0, 5.0));
        assert!(!same_length(Some(230.0), Some(198.0), 201.0, 5.0));
        // A video edit under an album track: search by the album's length.
        assert!(same_length(Some(198.0), Some(198.0), 260.0, 5.0));
        assert!(!same_length(None, Some(198.0), 198.0, 5.0));
    }
}
