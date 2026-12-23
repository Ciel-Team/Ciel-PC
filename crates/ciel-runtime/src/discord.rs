//! Shows the current song on the user's Discord profile, if they turn it on.

use std::{
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread,
    time::Duration,
};

use ciel_core::{links::public_art, pictures::sized};
use ciel_platform::discord::Discord;
use serde_json::{Value, json};

use ciel_core::model::Track;

use crate::{
    online::Online,
    player::{Now, local::is_youtube},
};

const KEY: &str = "discord";
const SITE: &str = "https://ciel.party";
/// Discord's numbers for the kinds of activity, as version 2 names them.
const ACTIVITIES: [(&str, u8); 4] = [
    ("playing", 0),
    ("listening", 2),
    ("watching", 3),
    ("competing", 5),
];
/// Member lists name the song, or else the artist.
const BY_SONG: u8 = 2;
const BY_ARTIST: u8 = 1;
/// Discord drops the whole card over a longer button.
const BUTTON: usize = 32;
const ART: u32 = 480;
/// The most and the fewest letters a line may have.
const LINE: (usize, usize) = (128, 2);
/// A song that starts this much off from before was moved by hand.
const MOVED: u64 = 2500;
/// Skipping through songs shows only the last one.
const SETTLE: Duration = Duration::from_millis(400);
const TRY_AGAIN: Duration = Duration::from_secs(15);

/// How the card reads, kept under version 2's names.
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Options {
    /// "playing", "listening", "watching" or "competing".
    pub activity_type: String,
    /// Whether member lists name the song rather than the artist.
    pub use_details: bool,
    pub button1_visible: bool,
    pub button1_text: String,
    pub button2_visible: bool,
    pub button2_text: String,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            activity_type: "listening".into(),
            use_details: true,
            button1_visible: true,
            button1_text: String::new(),
            button2_visible: true,
            button2_text: String::new(),
        }
    }
}

/// A button's text with {song_name}, {artist_name} and {album_name} filled in, cut to what
/// Discord takes, and the usual text when it comes out empty.
fn button(text: &str, usual: &str, track: &Track) -> String {
    let album = track
        .album
        .as_ref()
        .map(|a| a.name.as_str())
        .unwrap_or_default();
    let text = if text.trim().is_empty() { usual } else { text };
    let label = text
        .replace("{song_name}", &track.title)
        .replace("{artist_name}", &track.artist_line())
        .replace("{album_name}", album);
    let label = label.trim();
    if label.is_empty() {
        return usual.into();
    }
    match label.chars().count() <= BUTTON {
        true => label.into(),
        false => {
            let cut: String = label.chars().take(BUTTON - 1).collect();
            format!("{}…", cut.trim_end())
        }
    }
}

/// What is shown: the song, and the moment it would have started, in milliseconds.
#[derive(Clone, Default)]
struct Shown(Option<(Now, u64)>);

impl Shown {
    fn read(now: &Now) -> Self {
        let start = ciel_core::unix_ms().saturating_sub(u64::from(now.position) * 1000);
        Self((now.playing && now.track.is_some()).then(|| (now.clone(), start)))
    }

    /// Discord counts the seconds itself, so they alone are no news.
    fn is_news(&self, before: &Self) -> bool {
        match (&self.0, &before.0) {
            (Some((now, start)), Some((was, started))) => {
                let same = now.track.as_ref().map(|track| &track.video_id)
                    == was.track.as_ref().map(|track| &track.video_id);
                !same || now.duration != was.duration || start.abs_diff(*started) > MOVED
            }
            (None, None) => false,
            _ => true,
        }
    }

    fn card(&self, options: &Options) -> Option<Value> {
        let (now, start) = self.0.as_ref()?;
        let track = now.track.as_ref()?;
        // Only YouTube songs have a public page; another kind of id could reveal a folder
        // or add-on.
        let page =
            is_youtube(&track.video_id).then(|| format!("{SITE}/watch?v={}", track.video_id));
        let kind = ACTIVITIES
            .iter()
            .find(|(name, _)| *name == options.activity_type);
        let mut card = json!({
            "type": kind.map_or(2, |(_, number)| *number),
            "status_display_type": if options.use_details { BY_SONG } else { BY_ARTIST },
            "details": line(&track.title),
            "state": line(&track.artist_line()),
            "timestamps": { "start": start, "end": start + u64::from(now.duration) * 1000 },
        });
        let mut buttons = Vec::new();
        if let Some(page) = &page {
            card["details_url"] = json!(page);
            if options.button1_visible {
                let label = button(&options.button1_text, "Listen on Ciel", track);
                buttons.push(json!({ "label": label, "url": format!("{page}&ciel_install=1") }));
            }
        }
        if options.button2_visible {
            let label = button(&options.button2_text, "Visit Ciel", track);
            buttons.push(json!({ "label": label, "url": SITE }));
        }
        if !buttons.is_empty() {
            card["buttons"] = json!(buttons);
        }
        let art = track.thumbnail.as_deref().map(|art| sized(art, ART));
        if let Some(art) = art.and_then(|art| public_art(&art)) {
            card["assets"] = json!({ "large_image": art });
        }
        Some(card)
    }
}

/// Discord drops the whole card over a line that is too long or too short.
fn line(text: &str) -> String {
    let (most, fewest) = LINE;
    let mut line: String = text.chars().take(most).collect();
    while line.chars().count() < fewest {
        line.push('\u{200b}');
    }
    line
}

#[derive(Default)]
struct Inner {
    on: bool,
    options: Options,
    shown: Shown,
    cards: Option<Sender<Option<Value>>>,
}

#[derive(Clone, Default)]
pub struct Profile(Arc<Mutex<Inner>>);

impl Profile {
    /// Called with every change of the player.
    pub(crate) fn look(&self, now: &Now) {
        // The music is on its way, so this says nothing yet.
        if now.playing && (now.loading || now.duration == 0) {
            return;
        }
        let shown = Shown::read(now);
        let mut inner = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if shown.is_news(&inner.shown) {
            inner.shown = shown;
            if inner.on {
                inner.send();
            }
        }
    }

    pub(crate) fn turn(&self, on: bool, options: Options) {
        let mut inner = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if inner.on != on || inner.options != options {
            (inner.on, inner.options) = (on, options);
            inner.send();
        }
    }
}

impl Inner {
    fn send(&mut self) {
        let card = self.on.then(|| self.shown.card(&self.options)).flatten();
        let start = || {
            let (cards, receive) = channel();
            thread::spawn(move || keep_shown(&receive));
            cards
        };
        let _ = self.cards.get_or_insert_with(start).send(card);
    }
}

/// Keeps the latest song on the profile, waiting for Discord to open.
///
/// shortcut: a Discord restarted mid-song shows only the next one. Check it regularly if
/// that matters.
fn keep_shown(cards: &Receiver<Option<Value>>) {
    let (mut card, mut discord, mut done) = (None, None, true);
    loop {
        let next = match done {
            true => cards.recv().map_err(|_| RecvTimeoutError::Disconnected),
            false => cards.recv_timeout(TRY_AGAIN),
        };
        match next {
            Ok(first) => {
                thread::sleep(SETTLE);
                card = cards.try_iter().last().unwrap_or(first);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        // A Discord that isn't connected shows nothing already.
        done = card.is_none() && discord.is_none();
        if done {
            continue;
        }
        if discord.is_none() {
            discord = Discord::connect().ok();
        }
        let shown = discord.as_mut().map(|discord| discord.show(card.as_ref()));
        done = matches!(shown, Some(Ok(())));
        if !done {
            discord = None;
        }
    }
}

impl Profile {
    /// Whether it is on, and how the card reads, as last saved.
    pub fn read(online: &Online) -> (bool, Options) {
        let saved = online.store().settings.get(KEY).cloned();
        let on = saved.as_ref().is_some_and(|saved| saved["enabled"] == true);
        let options = saved
            .and_then(|saved| serde_json::from_value(saved).ok())
            .unwrap_or_default();
        (on, options)
    }

    pub fn save(&self, online: &Online, on: bool, options: Options) {
        let mut saved = json!(options);
        saved["enabled"] = json!(on);
        online.keep(KEY, saved);
        self.turn(on, options);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_new_song_a_jump_or_a_pause_is_news() {
        let mut now = Now {
            track: Some(Track {
                video_id: "ZVgHPSyEIqk".into(),
                title: "A".into(),
                ..Track::default()
            }),
            playing: true,
            position: 10,
            duration: 300,
            ..Now::default()
        };
        let before = Shown::read(&now);
        assert!(!Shown::read(&now).is_news(&before));
        now.position = 90;
        let jumped = Shown::read(&now);
        assert!(jumped.is_news(&before));
        let card = jumped.card(&Options::default()).unwrap();
        assert_eq!(card["details"].as_str().unwrap().chars().count(), 2);
        assert!(card["details_url"].is_string() && card.get("assets").is_none());
        let song = now.track.as_mut().unwrap();
        song.video_id = "file:C:\\Music\\a.flac".into();
        song.thumbnail = Some("https://a.example/token/a.jpg".into());
        let private = Shown::read(&now)
            .card(&Options::default())
            .unwrap()
            .to_string();
        assert!(!private.contains("Music") && !private.contains("token"));
        let song = now.track.as_ref().unwrap();
        let options = Options {
            button1_text: format!("{{song_name}} {}", "x".repeat(40)),
            ..Options::default()
        };
        assert_eq!(
            button(&options.button1_text, "x", song).chars().count(),
            BUTTON
        );
        assert_eq!(
            button("{album_name}", "Listen on Ciel", song),
            "Listen on Ciel"
        );
        now.playing = false;
        assert!(
            Shown::read(&now).is_news(&before)
                && Shown::read(&now).card(&Options::default()).is_none()
        );
    }
}
