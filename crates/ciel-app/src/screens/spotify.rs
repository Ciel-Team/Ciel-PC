//! Signing in to Spotify, its page, and finding a playlist's songs on YouTube Music.

use std::{sync::PoisonError, thread};

use anyhow::Result;
use ciel_core::{
    matching::Recording,
    model::Track,
    spotify::{self, MARK, SignedOut},
    youtube::YouTube,
};
use serde_json::Value;
use slint::{ComponentHandle, Model};

use super::{Screen, card, list, lists::Lists, song, tell};
use crate::{App, Browse, Item, Lists as ListView, Pages, Spotify as View, Toast};

const PAGE: &str = "/spotify";
/// The account's name, kept while signed in.
const NAME: &str = "spotify.name";
/// Songs looked up on YouTube Music at once, as today.
const FINDERS: usize = 6;

#[cfg(any(windows, target_os = "macos"))]
pub(super) use crate::spotify_page::ask;

/// shortcut: no Spotify on Linux yet, it comes with its sign-in window.
#[cfg(not(any(windows, target_os = "macos")))]
pub(super) fn ask(_: &str, _: Value) -> Result<Value> {
    anyhow::bail!("Spotify works on Windows and macOS only so far")
}

pub(super) fn join(app: &App, screen: &Screen) {
    let view = app.global::<View>();
    let name = screen.online.store().extension.get(NAME).cloned();
    let name = name.as_ref().and_then(Value::as_str);
    view.set_signed_in(name.is_some());
    view.set_name(name.unwrap_or_default().into());
    let on = screen.clone();
    view.on_retry(move || show(&on, PAGE));
    #[cfg(any(windows, target_os = "macos"))]
    {
        use crate::spotify_page;

        let profile = screen.online.profile();
        spotify_page::join(app, profile);
        // What may be left of a sign-in that was ended.
        if name.is_none() {
            spotify_page::forget(profile);
        }
        view.on_sign_in(sign_in(screen));
        let on = screen.clone();
        view.on_sign_out(move || {
            let app = on.window.unwrap();
            spotify_page::forget(on.online.profile());
            tell(&app, keep_name(&on, None));
            app.global::<View>().set_signed_in(false);
            app.global::<Browse>().set_grid(list([]));
        });
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn sign_in(screen: &Screen) -> impl Fn() + 'static {
    use std::{cell::RefCell, rc::Rc};

    use crate::{sign_in::SignInWindow, spotify_page};

    let open: Rc<RefCell<Option<SignInWindow>>> = Rc::default();
    let screen = screen.clone();
    move || {
        let (here, on) = (open.clone(), screen.clone());
        let folder = spotify_page::folder(screen.online.profile());
        let opened = SignInWindow::open(spotify_page::service(), folder, move |()| {
            // Later, since this window's own timer is running right now.
            let Some(sign_in) = here.take() else { return };
            let _ = slint::spawn_local(async move { sign_in.close() });
            let app = on.window.unwrap();
            app.global::<Toast>().invoke_say("Signing in…".into());
            let screen = on.clone();
            on.away(
                |_| spotify::name(ask),
                move |app, name| {
                    let kept = name.and_then(|name| {
                        app.global::<View>().set_name((&*name).into());
                        app.global::<View>().set_signed_in(true);
                        keep_name(&screen, Some(&name))
                    });
                    tell(app, kept);
                    show(&screen, &app.global::<Pages>().get_page());
                },
            );
        });
        match opened {
            Ok(sign_in) => drop(open.replace(Some(sign_in))),
            problem => tell(&screen.window.unwrap(), problem.map(drop)),
        }
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn keep_name(screen: &Screen, name: Option<&str>) -> Result<()> {
    let mut store = screen.online.store();
    match name {
        Some(name) => store.extension.set(NAME, name.into()),
        None => store.extension.remove(NAME),
    }
    store.extension.save()
}

/// Fills the Spotify page with the playlists.
pub(super) fn show(screen: &Screen, page: &str) {
    let app = screen.window.unwrap();
    let view = app.global::<View>();
    if page != PAGE || !view.get_signed_in() {
        return;
    }
    let browse = app.global::<Browse>();
    browse.set_grid(list([]));
    browse.set_grid_wide(false);
    browse.set_loading(true);
    view.set_problem("".into());
    screen.away(
        |_| spotify::playlists(ask),
        |app, playlists| {
            let view = app.global::<View>();
            if app.global::<Pages>().get_page() != PAGE {
                return;
            }
            let browse = app.global::<Browse>();
            browse.set_loading(false);
            match playlists {
                Ok(playlists) => browse.set_grid(list(playlists.iter().map(|one| Item {
                    kind: "spotify/playlist".into(),
                    ..card(one)
                }))),
                Err(problem) => {
                    view.set_signed_in(!problem.is::<SignedOut>());
                    view.set_problem(format!("{problem:#}").into());
                }
            }
        },
    );
}

/// Whether a song hasn't been found on YouTube Music, so it can't play.
fn is_lost(track: &Track) -> bool {
    track.video_id.starts_with(MARK)
}

/// The songs that can play, and where the one at `at` is among them.
pub(super) fn playable(mut tracks: Vec<Track>, at: usize) -> (Vec<Track>, usize) {
    let lost = tracks.iter().take(at).filter(|track| is_lost(track));
    let at = at - lost.count();
    tracks.retain(|track| !is_lost(track));
    (tracks, at)
}

impl Lists {
    /// Looks the playlist's songs up, a few at a time, for as long as it stays open.
    pub(super) fn find_songs(&self, app: &App, number: u32) {
        self.show_found(app);
        let mut open = self.lock();
        let Some(open) = open.as_mut() else { return };
        for _ in open.finders..FINDERS {
            open.finders += 1;
            let lists = self.clone();
            thread::spawn(move || {
                while let Some((at, track)) = lists.next_lost(number) {
                    let found = lists.find(&track);
                    let on = lists.clone();
                    let show = move |app: App| on.put(&app, number, at, found);
                    let _ = lists.screen.window.upgrade_in_event_loop(show);
                }
            });
        }
    }

    fn next_lost(&self, number: u32) -> Option<(usize, Track)> {
        let mut open = self.lock();
        let open = open.as_mut().filter(|_| self.is_open(number))?;
        let at = open.looked;
        let track = open.page.tracks.get(at).cloned();
        match track {
            Some(_) => open.looked += 1,
            None => open.finders -= 1,
        }
        Some((at, track?))
    }

    /// Songs found before are remembered until Ciel closes.
    fn find(&self, wanted: &Track) -> Option<Track> {
        let matched = || self.matched.lock().unwrap_or_else(PoisonError::into_inner);
        let known = matched().get(&wanted.video_id).cloned();
        if known.is_some() {
            return known;
        }
        let youtube = self.screen.online.youtube();
        let found = youtube.and_then(|youtube| find(&youtube, wanted));
        let found = found.unwrap_or_else(|problem| {
            eprintln!("spotify: {problem:#}");
            None
        })?;
        matched().insert(wanted.video_id.clone(), found.clone());
        Some(found)
    }

    fn put(&self, app: &App, number: u32, at: usize, found: Option<Track>) {
        if !self.is_open(number) {
            return;
        }
        if let Some(open) = self.lock().as_mut() {
            open.settled += 1;
            if let Some(found) = found {
                let rows = app.global::<ListView>().get_songs();
                rows.set_row_data(at, song(&found));
                self.screen.songs.know([found.clone()]);
                open.page.tracks[at] = found;
            }
        }
        self.show_found(app);
    }

    /// Says under the title how far the search is.
    fn show_found(&self, app: &App) {
        let open = self.lock();
        let Some(open) = open.as_ref() else { return };
        let (all, settled) = (open.page.tracks.len(), open.settled);
        let lost = open.page.tracks.iter().filter(|track| is_lost(track));
        let how = match lost.count() {
            _ if settled < all => format!(" • finding on YouTube Music, {settled} of {all}"),
            0 => String::new(),
            lost => format!(" • {lost} not on YouTube Music"),
        };
        let view = app.global::<ListView>();
        view.set_finding(settled < all || open.next.is_some());
        let mut info = view.get_info();
        info.line = format!("{} · {}{how}", open.page.subtitle, open.page.meta).into();
        view.set_info(info);
    }

    /// Makes a private YouTube Music playlist of the songs found.
    pub(super) fn import(&self) {
        let open = self.lock();
        let Some(open) = open.as_ref() else { return };
        let found = open.page.tracks.iter().filter(|track| !is_lost(track));
        let ids: Vec<String> = found.map(|track| track.video_id.clone()).collect();
        let title = open.page.title.clone();
        let app = self.screen.window.unwrap();
        app.global::<Toast>()
            .invoke_say("Making the playlist…".into());
        self.screen.ask(
            move |youtube| youtube.create_playlist(&title, "Imported from Spotify with Ciel", &ids),
            |app, made| match made {
                Ok(id) => {
                    app.global::<Toast>().invoke_say("Playlist made".into());
                    let page = format!("/playlist/VL{id}");
                    app.global::<Pages>().invoke_open(page.into());
                }
                Err(problem) => tell(app, Err(problem)),
            },
        );
    }
}

/// The same recording, or else what YouTube Music puts first, as today.
fn find(youtube: &YouTube, wanted: &Track) -> Result<Option<Track>> {
    let words = format!("{} {}", wanted.title, wanted.artist_line());
    let found = youtube.search_songs(&words)?;
    let first = found.first().cloned();
    Ok(Recording::from(wanted).best(found).or(first))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plays_the_chosen_song_past_those_not_found() {
        let track = |id: &str| Track {
            video_id: id.into(),
            ..Track::default()
        };
        let list = ["spotify:track:1", "a", "spotify:track:2", "b"].map(track);
        assert_eq!(
            playable(list.to_vec(), 3),
            (vec![track("a"), track("b")], 1)
        );
        assert_eq!(playable(list.to_vec(), 0).1, 0);
        assert!(playable(vec![track("spotify:track:1")], 0).0.is_empty());
    }
}
