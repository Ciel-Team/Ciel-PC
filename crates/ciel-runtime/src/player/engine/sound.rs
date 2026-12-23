//! Which output is used (Windows exclusive or normal) and what Audio Lab does to the
//! sound, saved where version 2 saved it.

use std::sync::{Arc, Mutex, PoisonError};

use std::time::{Duration, Instant};

use ciel_audio::{Speaker, lab};
use ciel_core::store::Store;
use serde_json::{Value, json};

use super::Engine;

const LAB: &str = "audioLab";
/// Version 2 keeps its desktop settings under this key of `ciel-desktop.json`.
const DESKTOP: &str = "settings";
const EXCLUSIVE: &str = "bitPerfectAudio";
const DEVICE: &str = "bitPerfectDeviceId";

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

/// The output chosen for exclusive output; none means the computer's default.
pub fn read_exclusive_device(store: &Store) -> Option<String> {
    let saved = store.desktop.get(DESKTOP).and_then(|s| s.get(DEVICE));
    saved.and_then(Value::as_str).map(str::to_owned)
}

/// The player's part: what is asked for, and what is open.
pub(in crate::player) struct Sound {
    lab: lab::Settings,
    exclusive: bool,
    device: Option<String>,
    /// The speaker in use is the exclusive output.
    open: bool,
    output: Arc<Output>,
}

impl Sound {
    pub(in crate::player) fn read(store: &Store, output: Arc<Output>) -> Self {
        Self {
            lab: read_lab(store),
            exclusive: read_exclusive(store),
            device: read_exclusive_device(store),
            open: false,
            output,
        }
    }
}

impl Engine {
    pub(super) fn open_speaker(&mut self) {
        // Settings shows what is true now, also when nothing is waiting to be played.
        if self.speaker.as_ref().is_some_and(Speaker::lost) {
            self.speaker = None;
            self.sound.open = false;
            self.show_output(false, None);
        }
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
        self.keep_desktop(EXCLUSIVE, json!(on));
        self.reopen();
    }

    pub(super) fn set_exclusive_device(&mut self, device: Option<String>) {
        self.keep_desktop(DEVICE, json!(device));
        self.sound.device = device;
        self.reopen();
    }

    fn keep_desktop(&self, key: &str, value: Value) {
        let mut store = self.online.store();
        let mut desktop = store.desktop.get(DESKTOP).cloned().unwrap_or(json!({}));
        if let Some(desktop) = desktop.as_object_mut() {
            desktop.insert(key.into(), value);
        }
        store.desktop.set(DESKTOP, desktop);
    }

    /// Exclusive output was refused, perhaps because another app had the device. Asked
    /// again when the listener presses play; never on its own, which would take the sound
    /// away from the app they are using.
    pub(super) fn retry_exclusive(&mut self) {
        if self.sound.exclusive && !self.sound.open && self.speaker.is_some() {
            self.reopen();
        }
    }

    fn reopen(&mut self) {
        // Opened again the next time a song needs it, the other way.
        self.speaker = None;
        self.speaker_tried = None;
        self.show_output(false, None);
        self.open_speaker();
    }

    /// As in version 2, effects are off while Ciel has the output to itself.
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
        match exclusive(self.sound.device.clone()) {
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
            (true, true, Some(about)) => format!("Active (WASAPI Exclusive): {about}"),
            (true, false, Some(why)) => {
                format!("Shared output · {why}. Pause and play to try again.")
            }
            // Nothing to say yet: the settings page words it.
            (false, ..) | (true, _, None) => String::new(),
        };
        self.sound.output.set(text);
    }
}

/// shortcut: always 48 kHz, Ciel's mixing rate, not the song's own. Open at the song's
/// rate if anyone hears a difference.
#[cfg(windows)]
fn exclusive(device: Option<String>) -> anyhow::Result<(Speaker, String)> {
    use ciel_platform::exclusive::Exclusive;

    struct Outlet(Exclusive);

    impl ciel_audio::Outlet for Outlet {
        fn lost(&self) -> bool {
            self.0.lost()
        }
    }

    let mut described = String::new();
    let speaker = Speaker::open_through(|rate, fill| {
        let output = Exclusive::open(rate, device, fill)?;
        described.clone_from(&output.described);
        Ok(Box::new(Outlet(output)))
    })?;
    Ok((speaker, described))
}

#[cfg(not(windows))]
fn exclusive(_: Option<String>) -> anyhow::Result<(Speaker, String)> {
    anyhow::bail!("Exclusive output only exists on Windows")
}
