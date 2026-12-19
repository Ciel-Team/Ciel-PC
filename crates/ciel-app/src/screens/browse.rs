//! Explore, Moods, and every See All, mood and genre page.

use std::{
    collections::HashSet,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU32, Ordering::Relaxed},
    },
};

use ciel_core::{
    model::{BrowsePage, CategoryGroup, Link, Shelf, Track},
    moods::{self, ACTIVITIES, When},
    player::{Source, SourceKind},
};
use slint::{Color, ComponentHandle, Image};

use super::{Screen, list, mood_art, pages, song, tell};
use crate::{App, Browse as View, Category, MenuRow, MoodTile, Pages};

#[derive(Clone)]
pub struct Browse {
    screen: Screen,
    /// The See All page's songs and title, for playing them as a list.
    tracks: Arc<Mutex<(String, Vec<Track>)>>,
    /// Counts pages asked for, so a slow answer never covers a newer page.
    asked: Arc<AtomicU32>,
}

impl Browse {
    pub fn join(app: &App, screen: &Screen) -> Self {
        let browse = Self {
            screen: screen.clone(),
            tracks: Arc::default(),
            asked: Arc::default(),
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
        view.on_retry(move || {
            let app = on.screen.window.unwrap();
            on.show(&app.global::<Pages>().get_page());
        });
        browse
    }

    pub fn show(&self, page: &str) {
        let app = self.screen.window.unwrap();
        if page == "/moods" {
            return self.show_moods(&app);
        }
        let link = match page.strip_prefix("/browse/") {
            Some(rest) => Some(link(rest)),
            None if page == "/explore" => None,
            None => return,
        };
        let view = app.global::<View>();
        view.set_loading(true);
        view.set_problem("".into());
        view.set_title(if link.is_some() { "" } else { "Explore" }.into());
        view.set_shelves(list([]));
        view.set_grid(list([]));
        view.set_tracks(list([]));
        view.set_categories(list([]));
        let number = self.asked.fetch_add(1, Relaxed) + 1;
        let browse = self.clone();
        self.screen.ask(
            move |youtube| match &link {
                Some(link) => Ok((youtube.browse(link)?.data, Vec::new())),
                None => {
                    let releases = youtube.new_releases(&[])?.shelves;
                    let page = BrowsePage {
                        title: "Explore".into(),
                        shelves: releases,
                        grid: Vec::new(),
                        tracks: Vec::new(),
                    };
                    Ok((page, youtube.categories()?))
                }
            },
            move |app, answer| {
                if browse.asked.load(Relaxed) != number {
                    return;
                }
                let view = app.global::<View>();
                view.set_loading(false);
                match answer {
                    Ok((page, groups)) => browse.fill(&view, page, &groups),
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

    fn show_moods(&self, app: &App) {
        let view = app.global::<View>();
        let activity = view.get_activity();
        let tiles = moods::suggested(now(), &activity)
            .into_iter()
            .map(|mood| MoodTile {
                id: mood.id.into(),
                title: mood.title.into(),
                art: Image::load_from_svg_data(mood_art::svg(mood).as_bytes()).unwrap_or_default(),
            });
        view.set_moods(list(tiles));
        let rows = ACTIVITIES.iter().map(|choice| MenuRow {
            id: (*choice).into(),
            text: (*choice).into(),
            checked: activity == *choice,
            ..MenuRow::default()
        });
        view.set_activities(list(rows));
    }

    fn play_mood(&self, id: &str) {
        let Some(mood) = moods::mood(id) else { return };
        let app = self.screen.window.unwrap();
        let view = app.global::<View>();
        if !view.get_starting().is_empty() {
            return;
        }
        view.set_starting(id.into());
        let (player, songs) = (self.screen.player.clone(), self.screen.songs.clone());
        self.screen.ask(
            move |youtube| moods::mix(youtube, mood),
            move |app, tracks| {
                app.global::<View>().set_starting("".into());
                let tracks = match tracks {
                    Ok(tracks) => tracks,
                    Err(problem) => return tell(app, Err(problem)),
                };
                songs.know(tracks.clone());
                let source = Source {
                    title: mood.title.into(),
                    kind: SourceKind::Radio,
                    id: Some(mood.id.into()),
                };
                player.edit(move |queue, _| queue.play_list(tracks, 0, &source));
            },
        );
    }
}

/// `ID` or `ID?params=P`, as `pages::page` writes them.
fn link(rest: &str) -> Link {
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
fn categories(groups: &[CategoryGroup]) -> Vec<Category> {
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

fn now() -> When {
    #[cfg(windows)]
    return ciel_platform::windows::local_time();
    // shortcut: noon on a weekday away from Windows, until Ciel runs elsewhere.
    #[cfg(not(windows))]
    When {
        year: 2026,
        month: 3,
        day: 3,
        weekday: 2,
        hour: 12,
    }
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
