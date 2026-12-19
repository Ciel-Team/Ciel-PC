//! Tells the account's YouTube Music history what is played, as 2.x does. One play is
//! a "started" report, a "really listening" one a few seconds in, then one for every
//! 30 seconds heard and a closing one. Nothing here can disturb the music.

use std::{thread, time::Duration};

use anyhow::{Context, Result};
use regex::Regex;
use serde_json::{Value, json};
use url::Url;

use super::{
    YouTube,
    client::{CLIENT, MUSIC, VERSION},
    read::string,
};

const EVERY: f64 = 30.0;
const LISTENING_AFTER: f64 = 5.0;
const TRIES: u32 = 3;
const YOUTUBE: &str = "https://www.youtube.com";

/// The addresses YouTube gives for reporting one play.
pub struct Play {
    /// The same random code goes with every report of one play.
    code: String,
    country: String,
    started: String,
    listening: Option<String>,
    listening_after: f64,
    watched: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum State {
    Playing,
    Paused,
}

/// Something to do away from the player, since both need the internet.
#[derive(Debug, PartialEq, Eq)]
pub enum Report {
    /// Call `YouTube::open_play` and hand the answer to `History::opened`.
    Open(String),
    /// Call `YouTube::send_report`.
    Send(String),
}

#[derive(Default)]
pub struct History {
    opening: Option<String>,
    current: Option<Heard>,
}

struct Heard {
    id: String,
    play: Play,
    furthest: f64,
    reported: f64,
    said_listening: bool,
}

impl History {
    /// Looks at the player every few seconds, and whenever it changes.
    pub fn look(&mut self, id: &str, seconds: f64, state: State) -> Vec<Report> {
        let mut reports = Vec::new();
        if self.current.as_ref().is_some_and(|heard| heard.id != id) {
            reports.extend(self.close());
        }
        let Some(heard) = &mut self.current else {
            if state == State::Playing && self.opening.as_deref() != Some(id) {
                self.opening = Some(id.to_owned());
                reports.push(Report::Open(id.to_owned()));
            }
            return reports;
        };
        heard.furthest = heard.furthest.max(seconds);
        if !heard.said_listening && seconds >= heard.play.listening_after {
            heard.said_listening = true;
            let listening = heard.play.listening.as_ref();
            reports.extend(listening.and_then(|url| heard.play.report(url, None)));
        }
        let due = match state {
            State::Playing => heard.furthest - heard.reported >= EVERY,
            State::Paused => heard.furthest > heard.reported,
        };
        if due {
            reports.extend(heard.watched(false));
        }
        reports
    }

    /// `play` is `None` when YouTube wouldn't take the report.
    pub fn opened(&mut self, id: &str, play: Option<Play>) {
        if self.opening.as_deref() == Some(id)
            && let Some(play) = play
        {
            self.opening = None;
            self.current = Some(Heard {
                id: id.to_owned(),
                play,
                furthest: 0.0,
                reported: 0.0,
                said_listening: false,
            });
        }
    }

    /// The song ended, was left, or Ciel is closing.
    pub fn close(&mut self) -> Option<Report> {
        self.opening = None;
        self.current.take()?.watched(true)
    }
}

impl Heard {
    fn watched(&mut self, last: bool) -> Option<Report> {
        self.reported = self.furthest;
        let seconds = self.furthest.floor().to_string();
        let state = if last { "paused" } else { "playing" };
        let mut details = vec![("st", "0"), ("et", &seconds), ("cmt", &seconds)];
        details.push(("state", state));
        if last {
            details.push(("final", "1"));
        }
        let url = self.play.watched.as_ref()?;
        self.play.report(url, Some(&details))
    }
}

impl Play {
    /// `details` is `None` for an address that already says who is asking.
    fn report(&self, address: &str, details: Option<&[(&str, &str)]>) -> Option<Report> {
        let mut ours = vec![("cpn", self.code.as_str())];
        if let Some(details) = details {
            ours.extend([("ver", "2"), ("c", CLIENT), ("cver", VERSION)]);
            ours.extend([
                ("cplayer", "UNIPLAYER"),
                ("hl", "en"),
                ("cr", &self.country),
            ]);
            ours.extend(details);
        }
        let mut url = Url::parse(address).ok()?;
        let theirs: Vec<(String, String)> = url
            .query_pairs()
            .filter(|(key, _)| ours.iter().all(|(name, _)| name != key))
            .map(|(key, value)| (key.into_owned(), value.into_owned()))
            .collect();
        url.query_pairs_mut()
            .clear()
            .extend_pairs(theirs)
            .extend_pairs(ours);
        Some(Report::Send(url.into()))
    }
}

impl YouTube {
    /// Registers that a song started. `None` when YouTube declines, which is no fault.
    pub fn open_play(&self, id: &str) -> Result<Option<Play>> {
        let mut tries = 1;
        loop {
            match self.try_open_play(id) {
                Err(_) if tries < TRIES => {
                    tries += 1;
                    thread::sleep(Duration::from_secs(2));
                }
                done => return done,
            }
        }
    }

    fn try_open_play(&self, id: &str) -> Result<Option<Play>> {
        let reply = self.call(
            "player",
            json!({
                "videoId": id,
                "contentCheckOk": true,
                "racyCheckOk": true,
                "playbackContext": { "contentPlaybackContext": {
                    "html5Preference": "HTML5_PREF_WANTS",
                    "referer": format!("{MUSIC}/watch?v={id}"),
                    "signatureTimestamp": self.player_date()?,
                }},
            }),
        )?;
        let Some(play) = read_play(&reply["playbackTracking"], &self.country) else {
            return Ok(None);
        };
        if let Some(Report::Send(url)) = play.report(&play.started, Some(&[])) {
            self.send_report(&url)?;
        }
        Ok(Some(play))
    }

    pub fn send_report(&self, url: &str) -> Result<()> {
        // The addresses come from YouTube's reply; the account's cookies go nowhere else.
        let host = Url::parse(url)?.host_str().unwrap_or_default().to_owned();
        anyhow::ensure!(
            url.starts_with("https://") && host.ends_with(".youtube.com"),
            "not one of YouTube's addresses"
        );
        self.get(url).map(drop)
    }

    /// YouTube only takes reports that name the date of its current player.
    fn player_date(&self) -> Result<u32> {
        let page = self.signed_out().get(&format!("{YOUTUBE}/iframe_api"))?;
        let version = first(r"player\\?/([0-9a-f]{8})\\?/", &page).context("no player version")?;
        let script = format!("{YOUTUBE}/s/player/{version}/player_ias.vflset/en_US/base.js");
        let script = self.signed_out().get(&script)?;
        let date = first(r"signatureTimestamp[:=](\d+)", &script).context("no player date")?;
        Ok(date.parse()?)
    }
}

fn first(pattern: &str, text: &str) -> Option<String> {
    let found = Regex::new(pattern).ok()?.captures(text)?;
    Some(found[1].to_owned())
}

fn read_play(tracking: &Value, country: &str) -> Option<Play> {
    let address = |key: &str| string(&tracking[key]["baseUrl"]);
    let after = tracking["atrUrl"]["elapsedMediaTimeSeconds"].as_f64();
    Some(Play {
        code: std::iter::repeat_with(|| match fastrand::u8(..64) {
            62 => '-',
            63 => '_',
            digit => char::from_digit(u32::from(digit) % 36, 36).unwrap_or('0'),
        })
        .take(16)
        .collect(),
        country: country.to_owned(),
        started: address("videostatsPlaybackUrl")?,
        listening: address("atrUrl"),
        listening_after: after.filter(|s| *s > 0.0).unwrap_or(LISTENING_AFTER),
        watched: address("videostatsWatchtimeUrl"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play() -> Play {
        let address =
            |name: &str| json!({ "baseUrl": format!("https://s.youtube.com/{name}?c=X&docid=a") });
        let tracking = json!({
            "videostatsPlaybackUrl": address("playback"),
            "videostatsWatchtimeUrl": address("watchtime"),
            "atrUrl": address("atr"),
        });
        read_play(&tracking, "CH").unwrap()
    }

    fn sent(reports: &[Report]) -> Vec<String> {
        let address = |report: &Report| match report {
            Report::Open(id) => format!("open {id}"),
            Report::Send(url) => {
                let url = Url::parse(url).unwrap();
                let get = |key| url.query_pairs().find(|(k, _)| k == key).map(|(_, v)| v);
                let heard = get("et").unwrap_or_default().into_owned();
                let last = get("final").map_or("", |_| " last");
                format!("{} {heard}{last}", &url.path()[1..])
            }
        };
        reports.iter().map(address).collect()
    }

    #[test]
    fn one_play_from_start_to_end() {
        let mut history = History::default();
        let look = |h: &mut History, at, state| sent(&h.look("a", at, state));
        assert_eq!(look(&mut history, 0.0, State::Playing), ["open a"]);
        assert!(look(&mut history, 1.0, State::Playing).is_empty());
        history.opened("a", Some(play()));
        assert_eq!(look(&mut history, 6.0, State::Playing), ["atr "]);
        assert_eq!(look(&mut history, 31.0, State::Playing), ["watchtime 31"]);
        assert_eq!(look(&mut history, 40.5, State::Paused), ["watchtime 40"]);
        assert!(look(&mut history, 40.5, State::Paused).is_empty());
        let next = history.look("b", 0.0, State::Playing);
        assert_eq!(sent(&next), ["watchtime 40 last", "open b"]);
    }

    #[test]
    fn a_song_left_before_it_registered_isnt_reported() {
        let mut history = History::default();
        history.look("a", 0.0, State::Playing);
        history.look("b", 0.0, State::Playing);
        history.opened("a", Some(play()));
        assert!(history.current.is_none());
    }

    #[test]
    fn replaces_details_instead_of_repeating_them() {
        let Some(Report::Send(url)) =
            play().report("https://s.youtube.com/p?c=X&docid=a", Some(&[]))
        else {
            panic!("no report")
        };
        assert_eq!(url.matches("&c=").count() + url.matches("?c=").count(), 1);
        assert!(url.contains("docid=a") && url.contains("cr=CH"));
    }
}
