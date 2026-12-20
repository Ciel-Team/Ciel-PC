//! Which way the sound goes out (Windows' exclusive output or the usual one) and what
//! Audio Lab does to it, saved where 2.x saves them.

use std::sync::{Arc, Mutex, PoisonError};

use std::time::{Duration, Instant};

use ciel_audio::{Speaker, lab};
use ciel_core::store::Store;
use serde_json::{Value, json};

use super::Engine;

const LAB: &str = "audioLab";
/// 2.x keeps its desktop settings under this key of `ciel-desktop.json`.
const DESKTOP: &str = "settings";
const EXCLUSIVE: &str = "bitPerfectAudio";

/// What the settings show about the output, kept up to date by the player.
#[derive(Default)]
pub struct Output(Mutex<String>);

impl Output {
    pub fn get(&self) -> String {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn set(&self, text: String) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = text;
    }
}

pub fn read_lab(store: &Store) -> lab::Settings {
    let saved = store.settings.get(LAB).cloned().unwrap_or_default();
    serde_json::from_value::<lab::Settings>(saved)
        .unwrap_or_default()
        .normalized()
}

pub fn read_exclusive(store: &Store) -> bool {
    let saved = store.desktop.get(DESKTOP);
    saved
        .and_then(|s| s.get(EXCLUSIVE))
        .and_then(Value::as_bool)
        == Some(true)
}

/// The player's part: what is asked for, and what is open.
pub(in crate::player) struct Sound {
    lab: lab::Settings,
    exclusive: bool,
    /// The speaker in use is the exclusive output.
    open: bool,
    output: Arc<Output>,
}

impl Sound {
    pub(in crate::player) fn read(store: &Store, output: Arc<Output>) -> Self {
        Self {
            lab: read_lab(store),
            exclusive: read_exclusive(store),
            open: false,
            output,
        }
    }
}

impl Engine {
    pub(super) fn open_speaker(&mut self) {
        let lost = self.speaker.as_ref().is_none_or(Speaker::lost);
        let waited = self
            .speaker_tried
            .is_none_or(|at| at.elapsed() > Duration::from_secs(1));
        if !lost || !waited || (self.front.is_none() && self.waiting_for.is_none()) {
            return;
        }
        self.speaker_tried = Some(Instant::now());
        match self.open_output() {
            Ok(speaker) => {
                self.speaker = Some(speaker);
                self.problem = None;
                self.set_volume();
                self.output_opened();
                self.karaoke.sent = false;
                if self.front.is_some() {
                    self.seek(self.position());
                }
            }
            Err(problem) => self.problem = Some(format!("{problem:#}")),
        }
    }

    pub(super) fn set_lab(&mut self, settings: lab::Settings) {
        self.sound.lab = settings.normalized();
        let mut store = self.online.store();
        store.settings.set(LAB, json!(self.sound.lab));
        drop(store);
        self.apply_lab();
    }

    pub(super) fn set_exclusive(&mut self, on: bool) {
        self.sound.exclusive = on;
        let mut store = self.online.store();
        let mut desktop = store.desktop.get(DESKTOP).cloned().unwrap_or(json!({}));
        if let Some(desktop) = desktop.as_object_mut() {
            desktop.insert(EXCLUSIVE.into(), json!(on));
        }
        store.desktop.set(DESKTOP, desktop);
        drop(store);
        // Opened again the next time a song needs it, the other way.
        self.speaker = None;
        self.speaker_tried = None;
        self.show_output(false, None);
        self.open_speaker();
    }

    /// As 2.x, effects stand aside while the output is Ciel's alone.
    fn apply_lab(&self) {
        if let Some(speaker) = &self.speaker {
            let lab = if self.sound.open {
                lab::Settings::default()
            } else {
                self.sound.lab.clone()
            };
            speaker.set_lab(lab);
        }
    }

    /// Exclusive output when asked for, falling back to the usual output when refused.
    pub(super) fn open_output(&mut self) -> anyhow::Result<Speaker> {
        self.sound.open = false;
        if !self.sound.exclusive {
            return Speaker::open();
        }
        match exclusive() {
            Ok((speaker, described)) => {
                self.sound.open = true;
                self.show_output(true, Some(described));
                Ok(speaker)
            }
            Err(problem) => {
                self.show_output(false, Some(format!("{problem:#}")));
                Speaker::open()
            }
        }
    }

    /// Called once the speaker is open.
    pub(super) fn output_opened(&self) {
        self.apply_lab();
    }

    fn show_output(&self, open: bool, about: Option<String>) {
        let text = match (self.sound.exclusive, open, about) {
            (false, ..) => "Off: Windows mixes Ciel with other apps".to_owned(),
            (true, true, Some(about)) => format!("Active: {about}"),
            (true, false, Some(why)) => format!("Normal output: {why}"),
            (true, _, None) => "Ready: tried when a song plays".to_owned(),
        };
        self.sound.output.set(text);
    }
}

/// shortcut: always 48 kHz, the rate Ciel mixes at, not the song's own; open at the song's
/// rate when someone hears the difference.
#[cfg(windows)]
fn exclusive() -> anyhow::Result<(Speaker, String)> {
    use ciel_platform::exclusive::Exclusive;

    struct Outlet(Exclusive);

    impl ciel_audio::Outlet for Outlet {
        fn lost(&self) -> bool {
            self.0.lost()
        }
    }

    let mut described = String::new();
    let speaker = Speaker::open_through(|rate, fill| {
        let output = Exclusive::open(rate, fill)?;
        described.clone_from(&output.described);
        Ok(Box::new(Outlet(output)))
    })?;
    Ok((speaker, described))
}

#[cfg(not(windows))]
fn exclusive() -> anyhow::Result<(Speaker, String)> {
    anyhow::bail!("Exclusive output only exists on Windows")
}
