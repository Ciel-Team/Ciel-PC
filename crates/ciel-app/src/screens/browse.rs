//! Explore, Moods, and every See All, mood and genre page.

use std::{
    collections::HashSet,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU32, Ordering::Relaxed},
    },
};

use anyhow::Result;
use ciel_core::{
    model::{BrowsePage, CategoryGroup, Item, Link, Shelf, Track},
    moods::ACTIVITIES,
    player::{Source, SourceKind},
    youtube::{Library, YouTube},
};
use slint::{Color, ComponentHandle, Model, VecModel};

use super::{Screen, list, pages, song, tell};
use crate::{Account, App, Browse as View, Category, Pages};

/// What a page asks YouTube for.
enum Wanted {
    Explore,
    Link(Link),
    Library(Library),
    /// The Library page: its newest playlists and albums.
    Shelf,
}

#[derive(Clone)]
pub struct Browse {
    pub(super) screen: Screen,
    /// The See All page's songs and title, for playing them as a list.
    tracks: Arc<Mutex<(String, Vec<Track>)>>,
    /// Counts pages asked for, so a slow answer never covers a newer page.
    asked: Arc<AtomicU32>,
    /// What asks for the rest of a library section.
    next: Arc<Mutex<Option<String>>>,
}

impl Browse {
    pub fn join(app: &App, screen: &Screen) -> Self {
        let browse = Self {
            screen: screen.clone(),
            tracks: Arc::default(),
            asked: Arc::default(),
            next: Arc::default(),
        };
        let view = app.global::<View>();
        view.set_activity(ACTIVITIES[0].into());
        let on = browse.clone();
        view.on_play(move |at| on.play(at as usize));
        let on = browse.clone();
        view.on_play_mood(move |id| on.play_mood(&id));
        let on = browse.clone();
        view.on_set_activity(move |activity| {
            let app = on.screen.window.unwrap();
            app.global::<View>().set_activity(activity);
            on.show_moods(&app);
        });
        let on = browse.clone();
        view.on_load_more(move || on.load_more());
        let on = browse.clone();
        view.on_retry(move || {
            let app = on.screen.window.unwrap();
            on.show(&app.global::<Pages>().get_page());
        });
        browse
    }

    pub fn show(&self, page: &str) {
        let app = self.screen.window.unwrap();
        // Songs on this computer need no account and no internet.
        self.asked.fetch_add(1, Relaxed);
        if super::saved::show(self, page) {
            return;
        }
        if page == "/moods" {
            return self.show_moods(&app);
        }
        let wanted = match page.strip_prefix("/browse/") {
            Some(rest) => Wanted::Link(link(rest)),
            None if page == "/explore" => Wanted::Explore,
            None if page == "/library" => Wanted::Shelf,
            None => match page.strip_prefix("/library/").and_then(section) {
                Some(section) => Wanted::Library(section),
                None => return,
            },
        };
        let signed_in = app.global::<Account>().get_signed_in();
        let view = app.global::<View>();
        view.set_loading(true);
        view.set_problem("".into());
        view.set_title(
            match &wanted {
                Wanted::Explore => "Explore",
                Wanted::Shelf => "Library",
                Wanted::Library(section) => section.title(),
                Wanted::Link(_) => "",
            }
            .into(),
        );
        view.set_has_more(false);
        *self.next.lock().unwrap_or_else(PoisonError::into_inner) = None;
        if !signed_in && matches!(wanted, Wanted::Library(_) | Wanted::Shelf) {
            view.set_loading(false);
            return;
        }
        view.set_shelves(list([]));
        view.set_grid(list([]));
        view.set_tracks(list([]));
        view.set_categories(list([]));
        let number = self.asked.fetch_add(1, Relaxed) + 1;
        let browse = self.clone();
        self.screen.ask(
            move |youtube| match wanted {
                Wanted::Link(link) => Ok((youtube.browse(&link)?.data, Vec::new(), None)),
                Wanted::Library(section) => {
                    let part = youtube.library(section)?;
                    Ok((part.data, Vec::new(), part.next))
                }
                Wanted::Shelf => Ok((newest(youtube)?, Vec::new(), None)),
                Wanted::Explore => {
                    let releases = youtube
                        .new_releases(&ciel_core::choices::feed_countries())?
                        .shelves;
                    let page = BrowsePage {
                        title: "Explore".into(),
                        shelves: releases,
                        grid: Vec::new(),
                        tracks: Vec::new(),
                    };
                    Ok((page, youtube.categories()?, None))
                }
            },
            move |app, answer| {
                if browse.asked.load(Relaxed) != number {
                    return;
                }
                let view = app.global::<View>();
                view.set_loading(false);
                match answer {
                    Ok((page, groups, next)) => {
                        view.set_has_more(next.is_some());
                        *browse.next.lock().unwrap_or_else(PoisonError::into_inner) = next;
                        browse.fill(&view, page, &groups);
                    }
                    Err(problem) => view.set_problem(format!("{problem:#}").into()),
                }
            },
        );
    }

    fn fill(&self, view: &View<'_>, page: BrowsePage, groups: &[CategoryGroup]) {
        let title = if page.title.is_empty() {
            "Browse"
        } else {
            &page.title
        };
        view.set_title(title.into());
        let explore = !groups.is_empty();
        let shelves: Vec<_> = page
            .shelves
            .iter()
            .filter(|s| !s.items.is_empty())
            .collect();
        let rows = match (explore, shelves.split_first()) {
            (true, Some((first, rest))) => releases(first)
                .into_iter()
                .chain(rest.iter().map(|s| pages::shelf(s)))
                .collect(),
            _ if page.grid.is_empty() => shelves.iter().map(|s| pages::shelf(s)).collect(),
            _ => Vec::new(),
        };
        view.set_shelves(list(rows));
        view.set_grid_wide(!page.grid.is_empty() && page.grid.iter().all(|item| item.wide));
        view.set_grid(list(page.grid.iter().map(super::card)));
        view.set_tracks(list(page.tracks.iter().map(song)));
        view.set_categories(list(categories(groups)));
        self.screen.songs.know(page.tracks.clone());
        *self.tracks.lock().unwrap_or_else(PoisonError::into_inner) = (title.into(), page.tracks);
    }

    /// The rest of a library section, added to what is on screen.
    fn load_more(&self) {
        let Some(token) = self
            .next
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        else {
            return;
        };
        let app = self.screen.window.unwrap();
        app.global::<View>().set_has_more(false);
        let (browse, number) = (self.clone(), self.asked.load(Relaxed));
        self.screen.ask(
            move |youtube| youtube.more_browse(&token).map(|part| (part, token)),
            move |app, part| {
                if browse.asked.load(Relaxed) != number {
                    return;
                }
                let view = app.global::<View>();
                let (part, token) = match part {
                    Ok(part) => part,
                    Err(problem) => return tell(app, Err(problem)),
                };
                let next = part.next.filter(|next| *next != token);
                view.set_has_more(next.is_some());
                *browse.next.lock().unwrap_or_else(PoisonError::into_inner) = next;
                add(&view.get_grid(), part.data.grid.iter().map(super::card));
                add(&view.get_tracks(), part.data.tracks.iter().map(song));
                browse.screen.songs.know(part.data.tracks.clone());
                let mut shown = browse.tracks.lock().unwrap_or_else(PoisonError::into_inner);
                shown.1.extend(part.data.tracks);
            },
        );
    }

    fn play(&self, at: usize) {
        let (title, tracks) = self
            .tracks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let app = self.screen.window.unwrap();
        let page = app.global::<Pages>().get_page();
        let source = Source {
            title,
            kind: SourceKind::Other,
            id: page.strip_prefix("/browse/").map(str::to_owned),
        };
        self.screen
            .player
            .edit(move |queue, _| queue.play_list(tracks, at, &source));
    }

    /// Songs found without YouTube, played as a list like a See All page's.
    pub(super) fn show_tracks(&self, view: &View<'_>, title: &str, tracks: Vec<Track>) {
        view.set_tracks(list(tracks.iter().map(song)));
        self.screen.songs.know(tracks.clone());
        *self.tracks.lock().unwrap_or_else(PoisonError::into_inner) = (title.into(), tracks);
    }
}

/// Adds rows to a list on screen.
fn add<T: Clone + 'static>(shown: &slint::ModelRc<T>, rows: impl Iterator<Item = T>) {
    if let Some(shown) = shown.as_any().downcast_ref::<VecModel<T>>() {
        shown.extend(rows);
    }
}

/// A library section by the name in its address, as today.
fn section(name: &str) -> Option<Library> {
    Some(match name {
        "recent" => Library::Recent,
        "artists" => Library::Artists,
        "albums" => Library::Albums,
        "songs" => Library::Songs,
        "made-for-you" => Library::MadeForYou,
        "playlists" => Library::Playlists,
        _ => return None,
    })
}

/// The Library page's Recently Added: playlists and albums in turn, twelve at most.
fn newest(youtube: &YouTube) -> Result<BrowsePage> {
    let playlists = youtube.library(Library::Playlists)?.data.grid;
    let albums = youtube.library(Library::Albums)?.data.grid;
    let mut grid: Vec<Item> = Vec::new();
    for i in 0..playlists.len().max(albums.len()) {
        grid.extend(playlists.get(i).into_iter().chain(albums.get(i)).cloned());
    }
    grid.truncate(12);
    Ok(BrowsePage {
        title: "Library".into(),
        shelves: Vec::new(),
        grid,
        tracks: Vec::new(),
    })
}

/// `ID` or `ID?params=P`, as `pages::page` writes them.
pub(super) fn link(rest: &str) -> Link {
    let (id, params) = match rest.split_once("?params=") {
        Some((id, params)) => (id, Some(params.to_owned())),
        None => (rest, None),
    };
    Link {
        browse_id: id.to_owned(),
        params,
    }
}

/// Explore's first shelf: six big cards, then the rest as a usual shelf.
fn releases(shelf: &Shelf) -> Vec<crate::Shelf> {
    let (first, rest) = shelf.items.split_at(shelf.items.len().min(6));
    let mut heroes = pages::shelf(&Shelf {
        items: first.to_vec(),
        ..shelf.clone()
    });
    heroes.layout = "hero".into();
    if heroes.title.is_empty() {
        heroes.title = "New releases".into();
    }
    let mut rows = vec![heroes];
    if !rest.is_empty() {
        rows.push(pages::shelf(&Shelf {
            items: rest.to_vec(),
            see_all: None,
            ..shelf.clone()
        }));
    }
    rows
}

/// Every mood and genre once, as today's uniqueCategories.
pub(super) fn categories(groups: &[CategoryGroup]) -> Vec<Category> {
    let mut seen = HashSet::new();
    let all = groups.iter().flat_map(|group| &group.categories);
    all.filter(|category| {
        seen.insert((
            category.link.browse_id.clone(),
            category.link.params.clone(),
        ))
    })
    .map(|category| Category {
        title: category.title.as_str().into(),
        tint: stripe(&category.color),
        page: pages::page(&category.link).into(),
    })
    .collect()
}

/// A category's own colour, a shade darker, from `rgb(r, g, b)`.
fn stripe(color: &str) -> Color {
    let mut parts = color
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|part| part.parse::<f32>().ok());
    let mut next = || parts.next().unwrap_or(68.0) * 0.92;
    let (r, g, b) = (next(), next(), next());
    Color::from_rgb_u8(r.round() as u8, g.round() as u8, b.round() as u8)
}

#[cfg(test)]
mod tests {
    #[test]
    fn see_all_addresses_keep_their_params() {
        let link = super::link("FEmusic_moods_and_genres_category?params=ggMPOg1uX");
        assert_eq!(link.browse_id, "FEmusic_moods_and_genres_category");
        assert_eq!(link.params.as_deref(), Some("ggMPOg1uX"));
        assert_eq!(
            super::super::pages::page(&link),
            "/browse/FEmusic_moods_and_genres_category?params=ggMPOg1uX"
        );
        assert_eq!(
            super::stripe("rgb(100, 0, 50)"),
            slint::Color::from_rgb_u8(92, 0, 46)
        );
    }
}
