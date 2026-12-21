//! The connection to YouTube Music, signed in as the channel chosen last time.

use std::{
    path::Path,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use anyhow::Result;
use ciel_core::{
    addons::{Addon, Addons},
    lyrics::{self, Finder, Found, Query},
    model::Track,
    player::ANONYMOUS,
    presence,
    store::Store,
    youtube::{Accounts, Channel, Cookies, Login, YouTube},
};
use serde_json::json;

/// 2.x's own entry: whether YouTube is connected, and the chosen channel.
const CHOICE: &str = "yt.prefs";
/// The sign-in, sealed.
const SESSION: &str = "yt.session";
/// The add-ons, sealed as 2.x seals them.
const ADDONS: &str = "sources";

/// What every part of the app shares.
#[derive(Clone)]
pub struct Online {
    youtube: Arc<Mutex<Option<YouTube>>>,
    store: Arc<Mutex<Store>>,
    seal: Arc<Seal>,
    pub servers: Arc<Addons>,
    profile: std::path::PathBuf,
}

impl Online {
    pub fn new(profile: &Path, store: Store) -> Self {
        Self {
            youtube: Arc::default(),
            store: Arc::new(Mutex::new(store)),
            seal: Arc::new(Seal::open(profile)),
            servers: Arc::default(),
            profile: profile.to_owned(),
        }
    }

    /// Sealed so only this Windows account can read it, as the sign-in is.
    pub fn seal(&self, text: &str) -> Result<String> {
        self.seal.seal(text)
    }

    pub fn unseal(&self, sealed: &str) -> Option<String> {
        self.seal.unseal(sealed)
    }

    pub fn profile(&self) -> &Path {
        &self.profile
    }

    pub fn store(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Tells the Ciel server, every few minutes from now on, that this app is open; the
    /// id it goes by is kept, and given back for saying goodbye with.
    pub fn presence(&self) -> String {
        let mut store = self.store();
        let kept = store
            .settings
            .get("presenceId")
            .and_then(|id| id.as_str())
            .map(str::to_owned);
        let id = kept.unwrap_or_else(|| {
            let id = presence::new_id();
            store.settings.set("presenceId", json!(id));
            id
        });
        let pinging = id.clone();
        std::thread::spawn(move || {
            loop {
                // Offline or the server is down: the next ping is soon enough.
                let wait = presence::ping(&pinging, true).unwrap_or(Duration::from_secs(300));
                std::thread::sleep(wait);
            }
        });
        id
    }

    /// Connects the first time, so call this away from the window.
    pub fn youtube(&self) -> Result<YouTube> {
        let mut youtube = self.youtube.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(youtube) = &*youtube {
            return Ok(youtube.clone());
        }
        let visitor = YouTube::connect()?;
        let connected = match self.saved_session() {
            Some(cookies) => visitor.signed_in(cookies, Login::of_channel(&self.account())),
            None => visitor,
        };
        Ok(youtube.insert(connected).clone())
    }

    /// A song's lyrics from the providers chosen in the settings. Takes seconds.
    pub fn lyrics(&self, track: &Track) -> Option<Found> {
        let settings = lyrics::Settings::read(&self.store().settings);
        let youtube = self.youtube().ok();
        Finder::default().find(
            youtube.as_ref(),
            Query::new(track),
            settings.enabled(),
            settings.prefer_syllables,
            Arc::new(|_, _| {}),
        )
    }

    /// The chosen channel's id, or what 2.x calls nobody.
    pub fn account(&self) -> String {
        let store = self.store();
        let chosen = store.extension.get(CHOICE);
        let chosen = chosen.filter(|choice| choice["connected"] == true);
        let id = chosen.and_then(|choice| choice["selectedChannelId"].as_str());
        id.unwrap_or(ANONYMOUS).to_owned()
    }

    /// Every channel this sign-in has. Asks YouTube.
    pub fn accounts(&self, cookies: &Cookies) -> Result<Accounts> {
        Accounts::read(&self.youtube()?, cookies)
    }

    pub fn cookies(&self) -> Option<Cookies> {
        self.youtube().ok()?.cookies()
    }

    pub fn sign_in(&self, cookies: Cookies, channel: &Channel) -> Result<()> {
        let signed_in = self.youtube()?.signed_in(cookies, channel.login.clone());
        self.replace(Some(signed_in));
        let choice = json!({ "connected": true, "selectedChannelId": channel.id });
        self.store().extension.set(CHOICE, choice);
        self.save_session()
    }

    /// Right after signing in: as the channel YouTube Music itself would use.
    #[cfg(any(windows, target_os = "macos"))]
    pub fn sign_in_first(&self, cookies: Cookies) -> Result<()> {
        use anyhow::Context;

        let accounts = self.accounts(&cookies)?;
        let before = self.account();
        let channel = accounts.choose(Some(&before));
        self.sign_in(
            cookies,
            channel.context("YouTube Music sees nobody signed in")?,
        )
    }

    pub fn sign_out(&self) -> Result<()> {
        let visitor = self.youtube().ok().map(|youtube| youtube.signed_out());
        self.replace(visitor);
        let mut store = self.store();
        let choice = json!({ "connected": false, "selectedChannelId": null });
        store.extension.set(CHOICE, choice);
        store.extension.remove(SESSION);
        store.extension.save()
    }

    /// A secret of the listener's, such as a ListenBrainz token, kept sealed in the settings.
    pub fn secret(&self, key: &str) -> Option<String> {
        let sealed = self.store().settings.get(key)?.as_str()?.to_owned();
        self.seal.unseal(&sealed)
    }

    /// Keeps a secret sealed; an empty one is forgotten.
    pub fn keep_secret(&self, key: &str, secret: &str) -> Result<()> {
        let value = match secret.is_empty() {
            true => serde_json::Value::Null,
            false => serde_json::Value::String(self.seal.seal(secret)?),
        };
        self.keep(key, value);
        Ok(())
    }

    /// Sets a setting and writes the file at once.
    pub fn keep(&self, key: &str, value: serde_json::Value) {
        let mut store = self.store();
        store.settings.set(key, value);
        if let Err(problem) = store.settings.save() {
            eprintln!("settings: {problem:#}");
        }
    }

    /// The add-ons in the person's order. The ones 2.x put there by itself are left out.
    pub fn addons(&self) -> Vec<Addon> {
        let saved = self.store().addons.get(ADDONS).cloned().unwrap_or_default();
        let text = saved["data"]
            .as_str()
            .and_then(|data| match saved["sealed"] == true {
                true => self.seal.unseal(data),
                false => Some(data.to_owned()),
            });
        let addons = text.and_then(|text| serde_json::from_str(&text).ok());
        let mut addons: Vec<Addon> = addons.unwrap_or_default();
        addons.retain(|addon| {
            !(addon.id.starts_with("ciel-") && addon.host().ends_with(".ciel.party"))
        });
        addons
    }

    pub fn save_addons(&self, addons: &[Addon]) -> Result<()> {
        let sealed = self.seal.seal(&serde_json::to_string(addons)?)?;
        let mut store = self.store();
        store
            .addons
            .set(ADDONS, json!({ "sealed": true, "data": sealed }));
        store.addons.save()
    }

    fn replace(&self, youtube: Option<YouTube>) {
        *self.youtube.lock().unwrap_or_else(PoisonError::into_inner) = youtube;
    }

    /// Google renews the sign-in as it goes, so this is also called on the way out.
    pub fn save_session(&self) -> Result<()> {
        let youtube = self.youtube.lock().unwrap_or_else(PoisonError::into_inner);
        let cookies = youtube.as_ref().and_then(YouTube::cookies);
        drop(youtube);
        if let Some(cookies) = cookies {
            let sealed = self.seal.seal(&serde_json::to_string(&cookies)?)?;
            self.store().extension.set(SESSION, json!(sealed));
        }
        self.store().extension.save()
    }

    fn saved_session(&self) -> Option<Cookies> {
        let sealed = self.store().extension.get(SESSION)?.as_str()?.to_owned();
        serde_json::from_str(&self.seal.unseal(&sealed)?).ok()
    }
}

#[cfg(any(windows, target_os = "macos"))]
struct Seal(Result<ciel_platform::secrets::Secrets>);

#[cfg(any(windows, target_os = "macos"))]
impl Seal {
    fn open(profile: &Path) -> Self {
        Self(ciel_platform::secrets::Secrets::open(profile))
    }

    fn seal(&self, text: &str) -> Result<String> {
        match &self.0 {
            Ok(secrets) => secrets.seal(text),
            Err(problem) => anyhow::bail!("the sign-in can’t be saved: {problem:#}"),
        }
    }

    fn unseal(&self, sealed: &str) -> Option<String> {
        self.0.as_ref().ok()?.unseal(sealed).ok()
    }
}

/// shortcut: no sign-in on Linux yet; it needs the Secret Service for its secrets.
#[cfg(not(any(windows, target_os = "macos")))]
struct Seal;

#[cfg(not(any(windows, target_os = "macos")))]
impl Seal {
    fn open(_: &Path) -> Self {
        Self
    }

    fn seal(&self, _: &str) -> Result<String> {
        anyhow::bail!("signing in works on Windows and macOS only so far")
    }

    fn unseal(&self, _: &str) -> Option<String> {
        None
    }
}
