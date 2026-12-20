//! Which page is open, and what Home and Search show.

use std::{
    cell::RefCell,
    mem,
    rc::Rc,
    sync::{Arc, Mutex, PoisonError},
};

use anyhow::Result;
use ciel_core::{
    model::{Layout, Link, Shelf},
    youtube::{Feed, YouTube},
};
use slint::{ComponentHandle, Model, VecModel};

use super::{
    Screen, artist::Artists, browse::Browse, card, list, lists::Lists, picks::Picks, radio::Radio,
    tint, track,
};
use crate::{App, Pages as View, Shelf as ShelfRow};

struct Pages {
    screen: Screen,
    lists: Lists,
    artists: Artists,
    browse: Browse,
    radio: Radio,
    picks: Picks,
    /// The pages before this one.
    before: RefCell<Vec<String>>,
    feed: Arc<Mutex<Option<Feed>>>,
}

pub fn join(app: &App, screen: &Screen) {
    let pages = Rc::new(Pages {
        screen: screen.clone(),
        lists: Lists::join(app, screen),
        artists: Artists::join(app, screen),
        browse: Browse::join(app, screen),
        radio: Radio::join(app, screen),
        picks: Picks::join(screen),
        before: RefCell::default(),
        feed: Arc::default(),
    });
    /// Gives a button its own handle to the pages.
    macro_rules! on {
        ($from:expr, $button:ident, |$pages:ident $(, $value:ident)*| $does:expr) => {
            let $pages = pages.clone();
            $from.$button(move |$($value),*| $does);
        };
    }
    let view = app.global::<View>();
    on!(view, on_open, |pages, page| pages.open(&page));
    on!(view, on_back, |pages| pages.back());
    on!(view, on_load_home, |pages| pages.load_home(true));
    on!(view, on_load_more_home, |pages| pages.load_home(false));
    super::search::join(app, screen);
    view.invoke_load_home();
}

impl Pages {
    fn open(&self, page: &str) {
        let app = self.screen.window.unwrap();
        let view = app.global::<View>();
        if let Some(words) = ciel_core::links::searched(page) {
            self.open("/search");
            let find = app.global::<crate::Find>();
            find.set_query(words.as_str().into());
            find.invoke_search(words.into());
            return;
        }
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
        let app = self.screen.window.unwrap();
        tint::clear(&app);
        self.screen.extras.clear(&app);
        self.lists.show(page);
        self.artists.show(page);
        self.browse.show(page);
        self.radio.show(page);
        super::spotify::show(&self.screen, page);
        super::replay::arrive(&self.screen, page);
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
                _ => youtube.home(&ciel_core::choices::feed_countries())?,
            };
            let shelves = mem::take(&mut next.shelves);
            songs.know(shelves.iter().flat_map(|s| &s.items).filter_map(track));
            let more = next.has_more();
            *feed = Some(next);
            Ok((shelves, more))
        };
        let (picks, browse) = (self.picks.clone(), self.browse.clone());
        self.screen.ask(read, move |app, part| {
            let view = app.global::<View>();
            view.set_home_loading(false);
            match part {
                Ok((shelves, more)) => {
                    show_shelves(&view, &shelves, again);
                    if again {
                        browse.show_moods(app);
                        picks.show(shelves);
                    }
                    view.set_home_has_more(more);
                }
                Err(problem) => view.set_home_problem(format!("{problem:#}").into()),
            }
        });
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
