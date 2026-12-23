//! Which YouTube songs play from an add-on's copy, and which were put back.

use std::{
    collections::HashMap,
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use ciel_core::addons::{Addon, Choices};
use serde_json::json;

use super::Online;

/// The add-on page's choices.
const CHOICES: &str = "addonChoices";
/// The songs put back on YouTube's own copy.
const ORIGINAL: &str = "originalVersion";
const MOST_ORIGINALS: usize = 500;
/// How long the menu says nothing better was found (`NOTE_MS`).
const NOTE: Duration = Duration::from_secs(15);

/// The songs a better copy is being looked for, and what a try by hand found nothing for.
#[derive(Default)]
pub(super) struct Looks {
    running: Vec<String>,
    nothing: Option<(String, Instant)>,
}

/// One search under way; it ends when this is dropped.
pub struct Look<'a> {
    looks: &'a Mutex<Looks>,
    id: String,
}

impl Drop for Look<'_> {
    fn drop(&mut self) {
        let mut looks = self.looks.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(at) = looks.running.iter().position(|id| *id == self.id) {
            looks.running.swap_remove(at);
        }
    }
}

impl Online {
    pub fn addon_choices(&self) -> Choices {
        let saved = self.store().settings.get(CHOICES).cloned();
        let saved = saved.and_then(|saved| serde_json::from_value(saved).ok());
        saved.unwrap_or_default()
    }

    pub fn set_addon_choices(&self, choices: Choices) {
        self.keep(CHOICES, json!(choices));
    }

    /// The add-ons to ask for a copy of a YouTube song, if any are to be: not in a party,
    /// where a sync can't wait, and not for a song put back on YouTube's own.
    pub fn takeover(&self, id: &str) -> Option<(Vec<Addon>, Choices)> {
        use ciel_core::choices::{IN_PARTY, on};
        let choices = self.addon_choices();
        if !choices.play_from_addons || on(&IN_PARTY) || self.is_original(id) {
            return None;
        }
        let mut addons = self.addons();
        addons.retain(|addon| addon.enabled);
        (!addons.is_empty()).then_some((addons, choices))
    }

    fn looks(&self) -> MutexGuard<'_, Looks> {
        self.looks.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn looking(&self, id: &str) -> Look<'_> {
        let mut looks = self.looks();
        looks.running.push(id.to_owned());
        if looks.nothing.as_ref().is_some_and(|(one, _)| one == id) {
            looks.nothing = None;
        }
        Look {
            looks: &self.looks,
            id: id.to_owned(),
        }
    }

    /// Whether a better copy of the song is being looked for right now.
    pub fn upgrading(&self, id: &str) -> bool {
        self.looks().running.iter().any(|one| one == id)
    }

    pub fn note_nothing_better(&self, id: &str) {
        self.looks().nothing = Some((id.to_owned(), Instant::now()));
    }

    /// Whether a try by hand has just found nothing better.
    pub fn nothing_better(&self, id: &str) -> bool {
        let looks = self.looks();
        let found = looks.nothing.as_ref();
        found.is_some_and(|(one, at)| one == id && at.elapsed() < NOTE)
    }

    fn places(&self) -> MutexGuard<'_, HashMap<String, String>> {
        self.taken.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The add-on song a YouTube one plays from, when it has been found.
    pub fn taken(&self, id: &str) -> Option<String> {
        self.places().get(id).cloned()
    }

    pub fn take(&self, id: &str, key: Option<String>) {
        let mut places = self.places();
        match key {
            Some(key) => places.insert(id.to_owned(), key),
            None => places.remove(id),
        };
    }

    fn originals(&self) -> Vec<String> {
        let saved = self.store().settings.get(ORIGINAL).cloned();
        let saved = saved.and_then(|saved| serde_json::from_value(saved).ok());
        saved.unwrap_or_default()
    }

    /// Whether the song was put back on YouTube's own copy.
    pub fn is_original(&self, id: &str) -> bool {
        self.originals().iter().any(|one| one == id)
    }

    pub fn set_original(&self, id: &str, on: bool) {
        let mut ids = self.originals();
        ids.retain(|one| one != id);
        if on {
            ids.push(id.to_owned());
            self.take(id, None);
        }
        let over = ids.len().saturating_sub(MOST_ORIGINALS);
        ids.drain(..over);
        self.keep(ORIGINAL, json!(ids));
    }
}
