//! Spotify's web player, hidden while Ciel reads playlists, as on Android. You sign in on
//! it, and only it holds your sign-in.

mod script;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use anyhow::Result;
use ciel_core::{model::Track, spotify::SignedOut};
use ciel_runtime::Runtime;
use dioxus::prelude::*;
use serde_json::Value;

use crate::web_player::{self, Site, WebPlayer, use_web_player};

pub const SITE: Site = Site {
    key: "spotify",
    name: "Spotify",
    url: "https://open.spotify.com/",
    host: "open.spotify.com",
    script: script::SCRIPT,
};
/// The account name, kept while signed in.
pub const NAME: &str = "spotify.name";

pub fn signed_in(runtime: &Runtime) -> bool {
    web_player::signed_in(runtime, &SITE)
}

/// The "Spotify Canvas" switch, saved as version 2 saved it.
pub fn canvas_wanted(runtime: &Runtime) -> bool {
    let store = runtime.online().store();
    let kept = store.settings.get("spotify");
    kept.and_then(|kept| kept["canvas"].as_bool())
        .unwrap_or(true)
}

/// Spotify's page, and what was read from it.
#[derive(Clone)]
pub struct Spotify {
    page: WebPlayer,
    /// Each song's clip, asked for once.
    clips: Arc<Mutex<HashMap<String, Option<String>>>>,
}

impl Spotify {
    /// Asks through the page. Waits for the answer, so call this away from the window.
    pub fn ask(&self, operation: &str, variables: Value) -> Result<Value> {
        let said = self.page.ask(operation, variables);
        // Spotify's pages look for their own.
        said.map_err(|problem| match problem.is::<web_player::SignedOut>() {
            true => SignedOut.into(),
            false => problem,
        })
    }

    /// Closes the page and deletes its files, the sign-in with them.
    pub fn forget(&self) {
        self.clips().clear();
        self.page.forget();
    }

    /// The song's Canvas on Spotify, when signed in there and the switch is on. Waits for
    /// the answer, as `ask` does.
    pub fn clip(&self, runtime: &Runtime, track: &Track) -> Option<String> {
        if !signed_in(runtime) || !canvas_wanted(runtime) {
            return None;
        }
        if let Some(found) = self.clips().get(&track.video_id) {
            return found.clone();
        }
        let ask = |operation: &str, variables| self.ask(operation, variables);
        let found = ciel_core::spotify::canvas(ask, track)
            .inspect_err(|problem| eprintln!("spotify canvas: {problem:#}"))
            .ok()?;
        self.clips().insert(track.video_id.clone(), found.clone());
        found
    }

    fn clips(&self) -> MutexGuard<'_, HashMap<String, Option<String>>> {
        self.clips.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Where Spotify's page keeps its files, the sign-in among them.
pub fn folder(profile: &Path) -> PathBuf {
    web_player::folder(profile, &SITE)
}

/// Makes Spotify's page available everywhere.
pub fn use_spotify() {
    let page = use_web_player(&SITE);
    let clips = use_hook(Arc::default);
    use_context_provider(move || Spotify { page, clips });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sign-ins saved by earlier versions are found under these.
    #[test]
    fn spotify_keeps_its_folder_and_saved_name() {
        assert_eq!(web_player::name_key(&SITE), NAME);
        let profile = Path::new("profile");
        assert_eq!(folder(profile), profile.join("spotify"));
    }
}
