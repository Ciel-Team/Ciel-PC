//! Which page is open, and what Home and Search show.

use std::{
    cell::RefCell,
    mem,
    rc::Rc,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU32, Ordering::Relaxed},
    },
};

use anyhow::Result;
use ciel_core::{
    model::{Layout, Link, Shelf, Track},
    player::{Source, SourceKind},
    youtube::{Feed, YouTube},
};
use slint::{ComponentHandle, Model, ModelRc, VecModel};

use super::{
    Screen, artist::Artists, browse::Browse, card, list, lists::Lists, radio::Radio, song, track,
};
use crate::{App, Music, Pages as View, Shelf as ShelfRow};

struct Pages {
    screen: Screen,
    lists: Lists,
    artists: Artists,
    browse: Browse,
    radio: Radio,
    /// The pages before this one.
    before: RefCell<Vec<String>>,
    feed: Arc<Mutex<Option<Feed>>>,
    found: Arc<Mutex<Vec<Track>>>,
    /// Counts searches, so a slow answer never covers a newer one.
    asked: Arc<AtomicU32>,
}

pub fn join(app: &App, screen: &Screen) {
    let pages = Rc::new(Pages {
        screen: screen.clone(),
        lists: Lists::join(app, screen),
        artists: Artists::join(app, screen),
        browse: Browse::join(app, screen),
        radio: Radio::join(app, screen),
        before: RefCell::default(),
        feed: Arc::default(),
        found: Arc::default(),
        asked: Arc::default(),
    });
    /// Gives a button its own handle to the pages.
    macro_rules! on {
        ($from:expr, $button:ident, |$pages:ident $(, $value:ident)*| $does:expr) => {
            let $pages = pages.clone();
            $from.$button(move |$($value),*| $does);
        };
    }
    let (view, music) = (app.global::<View>(), app.global::<Music>());
    on!(view, on_open, |pages, page| pages.open(&page));
    on!(view, on_back, |pages| pages.back());
    on!(view, on_load_home, |pages| pages.load_home(true));
    on!(view, on_load_more_home, |pages| pages.load_home(false));
    on!(view, on_search, |pages, words| pages.search(words.trim()));
    on!(music, on_play_list, |pages, at| pages.play_found(at));
    view.invoke_load_home();
}

impl Pages {
    fn open(&self, page: &str) {
        let app = self.screen.window.unwrap();
        let view = app.global::<View>();
        let current = view.get_page();
        if current != page {
            self.before.borrow_mut().push(current.into());
            view.set_page(page.into());
            view.set_can_go_back(true);
            self.arrive(page);
        }
    }

    fn back(&self) {
        let app = self.screen.window.unwrap();
        let view = app.global::<View>();
        let mut before = self.before.borrow_mut();
        let page = before.pop().unwrap_or("/".into());
        view.set_can_go_back(!before.is_empty());
        view.set_page(page.as_str().into());
        self.arrive(&page);
    }

    /// Each kind of page loads itself when its address comes up.
    fn arrive(&self, page: &str) {
        self.lists.show(page);
        self.artists.show(page);
        self.browse.show(page);
        self.radio.show(page);
    }

    /// From the start, or the part after what is there.
    fn load_home(&self, again: bool) {
        let app = self.screen.window.unwrap();
        let view = app.global::<View>();
        view.set_home_loading(true);
        view.set_home_problem("".into());
        let (feed, songs) = (self.feed.clone(), self.screen.songs.clone());
        let read = move |youtube: &YouTube| -> Result<(Vec<Shelf>, bool)> {
            let mut feed = feed.lock().unwrap_or_else(PoisonError::into_inner);
            let mut next = match &*feed {
                Some(feed) if !again => youtube.more_home(feed)?,
                _ => youtube.home(&[])?,
            };
            let shelves = mem::take(&mut next.shelves);
            songs.know(shelves.iter().flat_map(|s| &s.items).filter_map(track));
            let more = next.has_more();
            *feed = Some(next);
            Ok((shelves, more))
        };
        self.screen.ask(read, move |app, part| {
            let view = app.global::<View>();
            view.set_home_loading(false);
            match part {
                Ok((shelves, more)) => {
                    show_shelves(&view, &shelves, again);
                    view.set_home_has_more(more);
                }
                Err(problem) => view.set_home_problem(format!("{problem:#}").into()),
            }
        });
    }

    fn search(&self, words: &str) {
        if words.is_empty() {
            return;
        }
        let app = self.screen.window.unwrap();
        let view = app.global::<View>();
        view.set_searching(true);
        view.set_search_problem("".into());
        let number = self.asked.fetch_add(1, Relaxed) + 1;
        let (newest, found) = (self.asked.clone(), self.found.clone());
        let (words, songs) = (words.to_owned(), self.screen.songs.clone());
        self.screen.ask(
            move |youtube| youtube.search_songs(&words),
            move |app, tracks| {
                if newest.load(Relaxed) != number {
                    return;
                }
                let view = app.global::<View>();
                view.set_searching(false);
                view.set_searched(true);
                match tracks {
                    Ok(tracks) => {
                        view.set_found(list(tracks.iter().map(song)));
                        songs.know(tracks.clone());
                        *found.lock().unwrap_or_else(PoisonError::into_inner) = tracks;
                    }
                    Err(problem) => {
                        view.set_found(ModelRc::default());
                        view.set_search_problem(format!("{problem:#}").into());
                    }
                }
            },
        );
    }

    /// The whole list of results, starting at the one that was clicked.
    fn play_found(&self, at: i32) {
        let found = self.found.lock().unwrap_or_else(PoisonError::into_inner);
        let tracks = found.clone();
        let source = Source {
            title: "Search".into(),
            kind: SourceKind::Search,
            id: None,
        };
        let play = move |queue: &mut ciel_core::player::Queue, _| {
            queue.play_list(tracks, at as usize, &source)
        };
        self.screen.player.edit(play);
    }
}

/// Adds to the shelves on screen, so the ones already there stay as they are.
fn show_shelves(view: &View<'_>, shelves: &[Shelf], again: bool) {
    let new = shelves.iter().map(shelf);
    let shown = view.get_home();
    match shown.as_any().downcast_ref::<VecModel<ShelfRow>>() {
        Some(shown) if !again => shown.extend(new),
        _ => view.set_home(list(new)),
    }
}

pub(super) fn shelf(shelf: &Shelf) -> ShelfRow {
    let layout = match shelf.layout {
        Layout::Tracks => "tracks",
        Layout::Square => "square",
        Layout::Video => "video",
        Layout::Circle => "circle",
    };
    ShelfRow {
        title: shelf.title.as_str().into(),
        strapline: shelf.strapline.as_deref().unwrap_or_default().into(),
        layout: layout.into(),
        items: list(shelf.items.iter().map(card)),
        link: shelf.see_all.as_ref().map(page).unwrap_or_default().into(),
    }
}

/// The address today's app gives a "See All".
pub(super) fn page(link: &Link) -> String {
    let id = &link.browse_id;
    let kind = match id {
        _ if id.starts_with("VL") => "playlist",
        _ if id.starts_with("MPREb_") => "album",
        _ if id.starts_with("UC") => "artist",
        _ => "browse",
    };
    match &link.params {
        Some(params) if kind == "browse" => format!("/{kind}/{id}?params={params}"),
        _ => format!("/{kind}/{id}"),
    }
}
