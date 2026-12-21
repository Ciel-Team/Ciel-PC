//! What Apple Music and Ciel Canvas add: moving covers, and the top of an artist's page.

use std::sync::{
    Arc, Mutex, MutexGuard, OnceLock, PoisonError,
    atomic::{AtomicBool, Ordering::Relaxed},
};

use anyhow::Result;
use ciel_core::{
    apple::{Apple, ArtistArt, Motion, Quality},
    canvas,
    model::{ListPage, Track},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use slint::{Color, ComponentHandle};

use super::{Screen, tint};
use crate::{App, Artist, Look, Moving};

const KEY: &str = "apple";

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Settings {
    artist_art: bool,
    motion: bool,
    motion_quality: Quality,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            artist_art: true,
            motion: true,
            motion_quality: Quality::Auto,
        }
    }
}

/// Where a moving picture goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Spot {
    Song,
    Album,
    Artist,
    /// Behind Library's Replay cards, where moving pictures play.
    #[cfg(any(windows, target_os = "macos"))]
    Cards,
    /// Behind the welcome, the first time Ciel opens.
    #[cfg(any(windows, target_os = "macos"))]
    Welcome,
}

/// Turning one of these off ends the clip it belongs to.
type Switch = Arc<AtomicBool>;
type Bytes = Arc<Vec<u8>>;

#[derive(Default)]
struct Inner {
    settings: Mutex<Settings>,
    apple: OnceLock<Apple>,
    song: Mutex<Switch>,
    page: Mutex<Switch>,
    /// The last song's clip, for when the player is opened again.
    last: Mutex<Option<(String, Bytes)>>,
}

#[derive(Clone, Default)]
pub(super) struct Extras(Arc<Inner>);

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn join(app: &App, screen: &Screen) {
    let saved = screen.online.store().settings.get(KEY).cloned();
    let saved = saved.and_then(|saved| serde_json::from_value::<Settings>(saved).ok());
    let saved = saved.unwrap_or_default();
    *lock(&screen.extras.0.settings) = saved;
    let view = app.global::<Moving>();
    view.set_on(saved.motion);
    view.set_artist_art(saved.artist_art);
    let quality = json!(saved.motion_quality);
    view.set_quality(quality.as_str().unwrap_or_default().into());

    let on = screen.clone();
    view.on_save(move || on.save_choices());
    let on = screen.clone();
    view.on_watch(move |id| on.watch(&id));
}

impl Extras {
    /// Ends what is playing at a spot and gives the switch for what comes next.
    fn renew(&self, app: &App, spot: Spot) -> Switch {
        let switch = match spot {
            Spot::Song => &self.0.song,
            Spot::Album | Spot::Artist => &self.0.page,
            #[cfg(any(windows, target_os = "macos"))]
            Spot::Cards | Spot::Welcome => &self.0.page,
        };
        let new = Switch::new(AtomicBool::new(true));
        std::mem::replace(&mut *lock(switch), new.clone()).store(false, Relaxed);
        #[cfg(any(windows, target_os = "macos"))]
        spot.show(app, slint::Image::default());
        #[cfg(not(any(windows, target_os = "macos")))]
        let _ = app;
        new
    }

    /// Back to a page without any of it.
    pub(super) fn clear(&self, app: &App) {
        self.renew(app, Spot::Album);
        let view = app.global::<Moving>();
        view.set_apple(false);
        view.set_logo("".into());
    }
}

impl Screen {
    fn save_choices(&self) {
        let app = self.window.unwrap();
        let view = app.global::<Moving>();
        let quality = json!(view.get_quality().as_str());
        let settings = Settings {
            artist_art: view.get_artist_art(),
            motion: view.get_on(),
            motion_quality: serde_json::from_value(quality).unwrap_or_default(),
        };
        *lock(&self.extras.0.settings) = settings;
        *lock(&self.extras.0.last) = None;
        let mut store = self.online.store();
        store.settings.set(KEY, json!(settings));
        if let Err(problem) = store.settings.save() {
            eprintln!("moving covers: {problem:#}");
        }
    }

    /// Apple's catalogue where the person is. Call it away from the window.
    pub(super) fn apple(&self) -> Result<&Apple> {
        let apple = &self.extras.0.apple;
        if let Some(apple) = apple.get() {
            return Ok(apple);
        }
        let youtube = self.online.youtube()?;
        Ok(apple.get_or_init(|| Apple::new(youtube.country())))
    }

    /// Finds a clip and plays it at a spot, if moving covers are wanted at all.
    /// shortcut: Windows and macOS only, like videos; Linux has no video decoder yet.
    fn roll(
        &self,
        spot: Spot,
        find: impl FnOnce(&Self, Quality) -> Result<Option<Bytes>> + Send + 'static,
    ) {
        let app = self.window.unwrap();
        let on = self.extras.renew(&app, spot);
        let settings = *lock(&self.extras.0.settings);
        if !settings.motion || app.global::<Look>().get_still() {
            return;
        }
        #[cfg(any(windows, target_os = "macos"))]
        {
            let screen = self.clone();
            std::thread::spawn(move || {
                let play = || -> Result<()> {
                    #[cfg(windows)]
                    if ciel_platform::windows::is_metered() {
                        return Ok(());
                    }
                    match find(&screen, settings.motion_quality)? {
                        Some(clip) => super::motion::play(&screen.window, spot, &clip, &on),
                        None => Ok(()),
                    }
                };
                if let Err(problem) = play() {
                    eprintln!("moving cover: {problem:#}");
                }
            });
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        let _ = (on, find);
    }

    fn fetch(&self, motion: Option<Motion>, quality: Quality) -> Result<Option<Bytes>> {
        let Some(motion) = motion else {
            return Ok(None);
        };
        Ok(Some(Arc::new(self.apple()?.clip(&motion, quality)?)))
    }

    /// The playing song's cover came into sight, or went.
    fn watch(&self, id: &str) {
        let Some(track) = self.songs.get(id) else {
            self.extras.renew(&self.window.unwrap(), Spot::Song);
            return;
        };
        self.roll(Spot::Song, move |screen, quality| {
            let last = lock(&screen.extras.0.last).clone();
            if let Some((_, clip)) = last.filter(|(song, _)| *song == track.video_id) {
                return Ok(Some(clip));
            }
            let clip = screen.song_clip(&track, quality)?;
            *lock(&screen.extras.0.last) = clip.clone().map(|clip| (track.video_id, clip));
            Ok(clip)
        });
    }

    fn song_clip(&self, track: &Track, quality: Quality) -> Result<Option<Bytes>> {
        match canvas::clip(track) {
            Ok(Some(clip)) => return Ok(Some(Arc::new(clip))),
            Ok(None) => {}
            // Apple may still have one.
            Err(problem) => eprintln!("canvas: {problem:#}"),
        }
        let album = track.album.as_ref().map_or("", |album| &album.name);
        let artist = track.artist_line();
        let motion = self.apple()?.song_motion(&track.title, &artist, album)?;
        self.fetch(motion, quality)
    }

    pub(super) fn roll_album(&self, page: &ListPage) {
        let names: Vec<&str> = page.artists.iter().map(|a| a.name.as_str()).collect();
        self.roll_pick(Some((&page.title, &names.join(", "))), None);
    }

    /// An album's clip, named with its artist, or an artist's, or neither.
    pub(super) fn roll_pick(&self, album: Option<(&str, &str)>, artist: Option<&str>) {
        let album = album.map(|(album, by)| (album.to_owned(), by.to_owned()));
        let artist = artist.map(str::to_owned);
        self.roll(Spot::Album, move |screen, quality| {
            let motion = match (album, artist) {
                (Some((album, by)), _) => screen.apple()?.album_motion(&album, &by)?,
                (_, Some(name)) => screen.apple()?.artist(&name)?.and_then(|art| art.motion),
                _ => None,
            };
            screen.fetch(motion, quality)
        });
    }

    /// Puts Apple's picture, lettering and colours on an artist's page, if that is still the
    /// page when the answer comes.
    pub(super) fn dress_artist(
        &self,
        name: &str,
        has_picture: bool,
        still: impl FnOnce() -> bool + Send + 'static,
    ) {
        if !lock(&self.extras.0.settings).artist_art {
            return;
        }
        let (name, asking, screen) = (name.to_owned(), self.clone(), self.clone());
        self.ask(
            move |_| asking.apple()?.artist(&name),
            move |app, art| match art {
                Ok(Some(art)) if still() => screen.put_on(app, art, has_picture),
                Ok(_) => {}
                Err(problem) => eprintln!("Apple's artist page: {problem:#}"),
            },
        );
    }

    fn put_on(&self, app: &App, art: ArtistArt, has_picture: bool) {
        let view = app.global::<Moving>();
        if let Some((logo, shape)) = art.logo {
            view.set_logo_shape(shape as f32);
            view.set_logo(logo.into());
        }
        let moves = lock(&self.extras.0.settings).motion && !app.global::<Look>().get_still();
        let motion = art.motion.filter(|_| moves);
        // Otherwise YouTube's picture fills the page better.
        if motion.is_none() && !art.is_banner && has_picture {
            return;
        }
        app.global::<Artist>().set_picture(art.picture.into());
        let mut colors = [art.key, Some(art.accent)].into_iter().flatten();
        let dark = tint::dress(app, art.background, colors.find(|c| *c != art.background));
        let plain = if dark { [255; 3] } else { [17; 3] };
        let [r, g, b] = art.key.unwrap_or(plain);
        view.set_play(Color::from_rgb_u8(r, g, b));
        view.set_apple(true);
        self.roll(Spot::Artist, move |screen, quality| {
            screen.fetch(motion, quality)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_choices_as_2x_does() {
        let saved = json!({ "artistArt": false, "motion": true, "motionQuality": "high" });
        let settings: Settings = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(settings.motion_quality, Quality::High);
        assert_eq!(json!(settings), saved);
        let none: Settings = serde_json::from_value(json!({})).unwrap();
        assert_eq!(none, Settings::default());
    }
}
