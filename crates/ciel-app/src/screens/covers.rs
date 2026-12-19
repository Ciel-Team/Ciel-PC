//! Pictures for mood and genre tiles, borrowed from the first cover on each one's page.

use std::{
    cell::RefCell,
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError, mpsc::channel},
    thread,
};

use ciel_core::model::BrowsePage;
use slint::ComponentHandle;

use super::{Screen, browse::link};
use crate::{App, Pictures, pictures::Wash};

/// How many pages are asked for at the same time, as today.
const AT_ONCE: usize = 4;

thread_local! {
    /// The cover of each page, or `None` while it loads and when there is none.
    static COVERS: RefCell<HashMap<String, Option<String>>> = RefCell::default();
}

pub(super) fn join(app: &App, screen: &Screen) {
    let (wanted, receive) = channel::<String>();
    let receive = Arc::new(Mutex::new(receive));
    for _ in 0..AT_ONCE {
        let (receive, screen) = (receive.clone(), screen.clone());
        thread::spawn(move || {
            loop {
                let next = receive
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .recv();
                let Ok(page) = next else { return };
                let cover = cover(&screen, &page);
                let _ = screen.window.upgrade_in_event_loop(move |app| {
                    COVERS.with_borrow_mut(|covers| covers.insert(page, cover));
                    let pictures = app.global::<Pictures>();
                    pictures.set_loaded(pictures.get_loaded() + 1);
                });
            }
        });
    }
    app.global::<Pictures>()
        .on_tile(move |page, soft, tint, _| {
            COVERS.with_borrow_mut(|covers| {
                let known = covers.entry(page.to_string()).or_insert_with(|| {
                    let _ = wanted.send(page.into());
                    None
                });
                let wash = if soft { Wash::Multiply } else { Wash::Duotone };
                known
                    .as_ref()
                    .map(|cover| wash.address(cover, tint))
                    .unwrap_or_default()
                    .into()
            })
        });
}

fn cover(screen: &Screen, page: &str) -> Option<String> {
    let link = link(page.strip_prefix("/browse/")?);
    first(screen.online.youtube().ok()?.browse(&link).ok()?.data)
}

fn first(page: BrowsePage) -> Option<String> {
    let shelves = page.shelves.into_iter().flat_map(|shelf| shelf.items);
    let items = shelves.chain(page.grid).filter_map(|item| item.thumbnail);
    let tracks = page.tracks.into_iter().filter_map(|track| track.thumbnail);
    items.chain(tracks).next()
}
