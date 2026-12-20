//! Album and playlist pages: what they show and what their buttons play.

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU32, Ordering::Relaxed},
    },
};

use anyhow::Result;
use ciel_core::{
    model::{ListPage, Named, Track},
    player::{Move, Queue, Source, SourceKind},
    spotify::{self, MARK},
    youtube::Part,
};
use slint::{ComponentHandle, Model, VecModel};

use super::{
    Screen, list,
    list_info::info,
    pages::shelf,
    song,
    spotify::{ask, playable},
    tint,
};
use crate::{App, Item, ListInfo, Lists as View, Pages, online::Online};

pub(super) struct Open {
    pub(super) page: ListPage,
    kind: SourceKind,
    /// Where the rest of a long playlist starts.
    pub(super) next: Option<String>,
    /// For Spotify’s: how many songs were looked up and settled, and who is looking.
    pub(super) looked: usize,
    pub(super) settled: usize,
    pub(super) finders: usize,
}

#[derive(Clone)]
pub struct Lists {
    pub(super) screen: Screen,
    open: Arc<Mutex<Option<Open>>>,
    /// Counts pages asked for, so a slow answer never covers a newer page.
    asked: Arc<AtomicU32>,
    /// Spotify’s songs and what they are on YouTube Music.
    pub(super) matched: Arc<Mutex<HashMap<String, Track>>>,
}

impl Lists {
    pub fn join(app: &App, screen: &Screen) -> Self {
        let lists = Self {
            screen: screen.clone(),
            open: Arc::default(),
            asked: Arc::default(),
            matched: Arc::default(),
        };
        let view = app.global::<View>();
        let on = lists.clone();
        view.on_play(move |at| on.play(at as usize, Queue::play_list));
        let on = lists.clone();
        view.on_shuffle(move || {
            on.play(0, |queue, tracks, _, source| {
                queue.shuffle_list(tracks, source)
            })
        });
        let on = lists.clone();
        view.on_import(move || on.import());
        let on = lists.clone();
        view.on_save(move || on.save());
        let on = lists.clone();
        view.on_load_more(move || on.load_more());
        let on = lists.clone();
        view.on_arrange(move || on.arrange());
        let on = lists.clone();
        view.on_add_all(move |next| {
            on.play(0, move |queue, tracks, _, source| {
                queue.add(tracks, Some(source), next)
            })
        });
        let on = lists.clone();
        view.on_retry(move || {
            let app = on.screen.window.unwrap();
            on.show(&app.global::<Pages>().get_page());
        });
        lists
    }

    /// Loads the album or playlist a page address names, if it names one.
    pub fn show(&self, page: &str) {
        // Also for other pages, so nothing goes on loading behind them.
        let number = self.asked.fetch_add(1, Relaxed) + 1;
        let (kind, id) = match page.rsplit_once('/') {
            Some(("/album", id)) => (SourceKind::Album, id.to_owned()),
            Some(("/playlist", id)) => (SourceKind::Playlist, id.to_owned()),
            Some(("/spotify/playlist", id)) => (SourceKind::Playlist, format!("{MARK}{id}")),
            _ => return,
        };
        let app = self.screen.window.unwrap();
        let view = app.global::<View>();
        view.set_loading(true);
        view.set_problem("".into());
        view.set_more_problem("".into());
        view.set_has_more(false);
        view.set_info(ListInfo::default());
        view.set_songs(list([]));
        view.set_more(list([]));
        view.set_order("default".into());
        view.set_words("".into());
        view.set_searching(false);
        view.set_finding(false);
        *self.lock() = None;
        let lists = self.clone();
        let read = move |online: &Online| -> Result<Part<ListPage>> {
            if let Some(id) = id.strip_prefix(MARK) {
                return spotify::playlist(ask, id);
            }
            match kind {
                SourceKind::Album => Ok(Part {
                    data: with_album_credits(online.youtube()?.album(&id)?),
                    next: None,
                }),
                _ => online.youtube()?.playlist(&id),
            }
        };
        self.screen.away(read, move |app, part| {
            if lists.asked.load(Relaxed) != number {
                return;
            }
            let view = app.global::<View>();
            view.set_loading(false);
            match part {
                Ok(part) => {
                    lists.fill(&view, kind, part);
                    lists.go_on(app, number);
                }
                Err(problem) => view.set_problem(format!("{problem:#}").into()),
            }
        });
    }

    /// Spotify’s lists are read to their end and looked up, since importing takes them whole.
    fn go_on(&self, app: &App, number: u32) {
        let spotify = |open: &Open| open.page.id.starts_with(MARK);
        if self.lock().as_ref().is_some_and(spotify) {
            self.find_songs(app, number);
            self.load_more();
        }
    }

    pub(super) fn is_open(&self, number: u32) -> bool {
        self.asked.load(Relaxed) == number
    }

    pub(super) fn lock(&self) -> std::sync::MutexGuard<'_, Option<Open>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn fill(&self, view: &View<'_>, kind: SourceKind, part: Part<ListPage>) {
        let page = part.data;
        self.screen.songs.know(page.tracks.clone());
        let art = page.thumbnail.as_deref().unwrap_or_default();
        tint::paint(&self.screen, art, false);
        if kind == SourceKind::Album {
            self.screen.roll_album(&page);
        }
        view.set_info(info(&page, kind));
        view.set_songs(list(page.tracks.iter().map(song)));
        view.set_more(list(page.more.iter().map(shelf)));
        view.set_has_more(part.next.is_some());
        *self.lock() = Some(Open {
            page,
            kind,
            next: part.next,
            looked: 0,
            settled: 0,
            finders: 0,
        });
    }

    /// The next part of a long playlist, added under what is there.
    fn load_more(&self) {
        let Some(token) = self.lock().as_mut().and_then(|open| open.next.take()) else {
            return;
        };
        let app = self.screen.window.unwrap();
        let view = app.global::<View>();
        view.set_loading_more(true);
        view.set_more_problem("".into());
        let (number, lists) = (self.asked.load(Relaxed), self.clone());
        let asked = token.clone();
        self.screen.away(
            move |online| match asked.starts_with(MARK) {
                true => spotify::more(ask, &asked),
                false => online.youtube()?.more_tracks(&asked),
            },
            move |app, part| {
                if lists.asked.load(Relaxed) != number {
                    return;
                }
                let view = app.global::<View>();
                view.set_loading_more(false);
                let mut held = lists.lock();
                let Some(open) = held.as_mut() else { return };
                match part {
                    Ok(part) => {
                        lists.screen.songs.know(part.data.clone());
                        let shown = view.get_songs();
                        if let Some(shown) = shown.as_any().downcast_ref::<VecModel<Item>>() {
                            shown.extend(part.data.iter().map(song));
                        }
                        open.page.tracks.extend(part.data);
                        view.set_has_more(part.next.is_some());
                        open.next = part.next;
                        drop(held);
                        lists.go_on(app, number);
                    }
                    Err(problem) => {
                        // Kept, so Try Again asks for the same part.
                        open.next = Some(token);
                        view.set_more_problem(format!("{problem:#}").into());
                    }
                }
            },
        );
    }

    /// From a row, without Spotify’s songs that weren’t found.
    fn play(
        &self,
        at: usize,
        start: impl FnOnce(&mut Queue, Vec<Track>, usize, &Source) -> Move + Send + 'static,
    ) {
        let open = self.lock();
        let Some(open) = open.as_ref() else { return };
        let app = self.screen.window.unwrap();
        let view = app.global::<View>();
        let tracks = arranged(&open.page.tracks, &view.get_order(), &view.get_words());
        let (tracks, at) = playable(tracks, at);
        if tracks.is_empty() {
            return;
        }
        let source = source(open);
        self.screen
            .player
            .edit(move |queue, _| start(queue, tracks, at, &source));
    }

    /// Shows the songs in the order and with the words picked.
    fn arrange(&self) {
        let open = self.lock();
        let Some(open) = open.as_ref() else { return };
        let app = self.screen.window.unwrap();
        let view = app.global::<View>();
        let shown = arranged(&open.page.tracks, &view.get_order(), &view.get_words());
        view.set_songs(list(shown.iter().map(song)));
    }

    fn save(&self) {
        let Some(saved) = self
            .lock()
            .as_ref()
            .and_then(|open| open.page.library.clone())
        else {
            return;
        };
        let app = self.screen.window.unwrap();
        let view = app.global::<View>();
        let mut info = view.get_info();
        info.saved = !saved.saved;
        view.set_info(info);
        let lists = self.clone();
        self.screen.ask(
            move |youtube| youtube.set_saved(&saved.playlist_id, !saved.saved),
            move |app, done| match done {
                Ok(()) => {
                    let mut open = lists.lock();
                    let library = open.as_mut().and_then(|open| open.page.library.as_mut());
                    if let Some(library) = library {
                        library.saved = !saved.saved;
                    }
                }
                Err(problem) => {
                    // Put the button back as it was.
                    let view = app.global::<View>();
                    let mut shown = view.get_info();
                    shown.saved = saved.saved;
                    view.set_info(shown);
                    super::tell(app, Err(problem));
                }
            },
        );
    }
}

/// Today's album orders, then its search over titles and artists.
fn arranged(tracks: &[Track], order: &str, words: &str) -> Vec<Track> {
    let mut shown = tracks.to_vec();
    match order {
        "title-asc" => shown.sort_by_cached_key(|track| track.title.to_lowercase()),
        "title-desc" => {
            shown.sort_by_cached_key(|track| std::cmp::Reverse(track.title.to_lowercase()))
        }
        "reverse" => shown.reverse(),
        _ => {}
    }
    let words = words.trim().to_lowercase();
    if !words.is_empty() {
        shown.retain(|track| {
            format!("{} {}", track.title, track.artist_line())
                .to_lowercase()
                .contains(&words)
        });
    }
    shown
}

/// Album songs carry no artist or cover of their own, so the queue credits the album's.
fn with_album_credits(mut album: ListPage) -> ListPage {
    let named = Named {
        name: album.title.clone(),
        id: Some(album.id.clone()),
    };
    for track in &mut album.tracks {
        if track.artists.is_empty() {
            track.artists.clone_from(&album.artists);
        }
        if track.thumbnail.is_none() {
            track.thumbnail.clone_from(&album.thumbnail);
        }
        if track.album.is_none() {
            track.album = Some(named.clone());
        }
    }
    album
}

fn source(open: &Open) -> Source {
    Source {
        title: open.page.title.clone(),
        kind: open.kind,
        id: Some(open.page.id.clone()),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn albums_sort_and_search_as_today() {
        let track = |title: &str| ciel_core::model::Track {
            title: title.into(),
            ..Default::default()
        };
        let tracks = [track("b"), track("A"), track("c")];
        let titles = |order: &str, words: &str| -> Vec<String> {
            super::arranged(&tracks, order, words)
                .into_iter()
                .map(|t| t.title)
                .collect()
        };
        assert_eq!(titles("default", ""), ["b", "A", "c"]);
        assert_eq!(titles("title-asc", ""), ["A", "b", "c"]);
        assert_eq!(titles("title-desc", ""), ["c", "b", "A"]);
        assert_eq!(titles("reverse", " C "), ["c"]);
    }

    use ciel_core::model::{ListPage, Named, Track};

    #[test]
    fn album_songs_take_the_albums_artist_and_cover() {
        let album = ListPage {
            id: "MPREb_1".into(),
            title: "OK Computer".into(),
            subtitle: String::new(),
            meta: String::new(),
            description: None,
            thumbnail: Some("cover".into()),
            artists: vec![Named {
                name: "Radiohead".into(),
                id: None,
            }],
            explicit: false,
            library: None,
            tracks: vec![Track {
                video_id: "a".into(),
                ..Track::default()
            }],
            playlist_id: None,
            more: Vec::new(),
        };
        let track = &super::with_album_credits(album).tracks[0];
        assert_eq!(track.artist_line(), "Radiohead");
        assert_eq!(track.thumbnail.as_deref(), Some("cover"));
        let album = track.album.as_ref().map(|a| a.name.as_str());
        assert_eq!(album, Some("OK Computer"));
    }
}
