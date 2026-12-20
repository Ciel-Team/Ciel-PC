//! An artist's page: picture, top songs, newest release and shelves.

use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicU32, Ordering::Relaxed},
};

use ciel_core::{
    links::{Preview, share},
    model::{ArtistPage, Item, Kind, ListPage, Shelf},
    player::{Source, SourceKind},
};
use slint::ComponentHandle;

use super::{Screen, card, list, pages::shelf, song, tint};
use crate::{App, Artist as View, Item as ItemRow, Pages};

#[derive(Clone)]
pub struct Artists {
    screen: Screen,
    open: Arc<Mutex<Option<ArtistPage>>>,
    /// Counts pages asked for, so a slow answer never covers a newer page.
    asked: Arc<AtomicU32>,
}

impl Artists {
    pub fn join(app: &App, screen: &Screen) -> Self {
        let artists = Self {
            screen: screen.clone(),
            open: Arc::default(),
            asked: Arc::default(),
        };
        let view = app.global::<View>();
        let on = artists.clone();
        view.on_play(move |at| on.play(at as usize));
        let on = artists.clone();
        view.on_add_all(move |next| {
            let open = on.open.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(page) = open.as_ref() else { return };
            let tracks = page.top_songs.clone();
            on.screen
                .player
                .edit(move |queue, _| queue.add(tracks, None, next));
        });
        let on = artists.clone();
        view.on_retry(move || {
            let app = on.screen.window.unwrap();
            on.show(&app.global::<Pages>().get_page());
        });
        artists
    }

    pub fn show(&self, page: &str) {
        let Some(id) = page.strip_prefix("/artist/").map(str::to_owned) else {
            return;
        };
        let app = self.screen.window.unwrap();
        let view = app.global::<View>();
        view.set_loading(true);
        view.set_problem("".into());
        view.set_name("".into());
        view.set_audience("".into());
        view.set_picture("".into());
        view.set_about("".into());
        view.set_top_songs(list([]));
        view.set_top_link("".into());
        view.set_latest(ItemRow::default());
        view.set_latest_songs("".into());
        view.set_shelves(list([]));
        *self.open.lock().unwrap_or_else(PoisonError::into_inner) = None;
        let number = self.asked.fetch_add(1, Relaxed) + 1;
        let artists = self.clone();
        self.screen.ask(
            move |youtube| youtube.artist(&id),
            move |app, page| {
                if artists.asked.load(Relaxed) != number {
                    return;
                }
                let view = app.global::<View>();
                view.set_loading(false);
                match page {
                    Ok(page) => artists.fill(&view, page, number),
                    Err(problem) => view.set_problem(format!("{problem:#}").into()),
                }
            },
        );
    }

    fn fill(&self, view: &View<'_>, page: ArtistPage, number: u32) {
        self.screen.songs.know(page.top_songs.clone());
        view.set_name(page.name.as_str().into());
        view.set_audience(page.audience.as_deref().unwrap_or_default().into());
        let hero = page.hero_image.as_deref().unwrap_or_default();
        view.set_picture(hero.into());
        tint::paint(&self.screen, hero, true);
        let asked = self.asked.clone();
        let still = move || asked.load(Relaxed) == number;
        self.screen
            .dress_artist(&page.name, !hero.is_empty(), still);
        let about = Preview {
            title: &page.name,
            art: hero,
            ..Preview::default()
        };
        view.set_share(share("artist", &page.id, about).unwrap_or_default().into());
        view.set_about(page.description.as_deref().unwrap_or_default().into());
        view.set_top_songs(list(page.top_songs.iter().map(song)));
        let link = page.top_songs_see_all.as_ref().map(super::pages::page);
        view.set_top_link(link.unwrap_or_default().into());
        if let Some(latest) = latest_release(&page.shelves) {
            view.set_latest(card(latest));
            self.count_songs(latest, number);
        }
        view.set_shelves(list(page.shelves.iter().map(shelf)));
        *self.open.lock().unwrap_or_else(PoisonError::into_inner) = Some(page);
    }

    /// Says how many songs the newest release has, once its own page tells.
    fn count_songs(&self, latest: &Item, number: u32) {
        let (artists, id, album) = (self.clone(), latest.id.clone(), latest.kind == Kind::Album);
        self.screen.ask(
            move |youtube| match album {
                true => youtube.album(&id),
                false => Ok(youtube.playlist(&id)?.data),
            },
            move |app, page| {
                if let (Ok(page), true) = (page, artists.asked.load(Relaxed) == number) {
                    app.global::<View>().set_latest_songs(songs(&page).into());
                }
            },
        );
    }

    fn play(&self, at: usize) {
        let open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(page) = open.as_ref() else { return };
        let tracks = page.top_songs.clone();
        let source = Source {
            title: format!("{}: Top Songs", page.name),
            kind: SourceKind::Artist,
            id: Some(page.id.clone()),
        };
        self.screen
            .player
            .edit(move |queue, _| queue.play_list(tracks, at, &source));
    }
}

/// "12 songs", as YouTube words it, or counted when it doesn't.
fn songs(page: &ListPage) -> String {
    let said = page.meta.split('•').map(str::trim);
    let mut said = said.filter(|part| part.ends_with("song") || part.ends_with("songs"));
    match (said.next_back(), page.tracks.len()) {
        (Some(said), _) => said.into(),
        (None, 0) => String::new(),
        (None, 1) => "1 song".into(),
        (None, count) => format!("{count} songs"),
    }
}

/// The newest album or single by the year in its subtitle, else a playlist, as today.
fn latest_release(shelves: &[Shelf]) -> Option<&Item> {
    let of = |kind| {
        let items = shelves.iter().flat_map(|shelf| &shelf.items);
        items.filter(move |item| item.kind == kind)
    };
    let year = |item: &Item| {
        let words = item.subtitle.split(|c: char| !c.is_ascii_digit());
        let years = words.filter(|w| w.len() == 4 && (w.starts_with("19") || w.starts_with("20")));
        years
            .filter_map(|w| w.parse::<i32>().ok())
            .next()
            .unwrap_or(-1)
    };
    let mut candidates: Vec<&Item> = of(Kind::Album).collect();
    if candidates.is_empty() {
        candidates = of(Kind::Playlist).collect();
    }
    // The first of the newest, since a tie keeps the one met first.
    let newest = candidates.iter().map(|item| year(item)).max()?;
    candidates.into_iter().find(|item| year(item) == newest)
}

#[cfg(test)]
mod tests {
    use ciel_core::model::{Item, Kind, Layout, Shelf};

    fn item(kind: Kind, id: &str, subtitle: &str) -> Item {
        Item {
            kind,
            id: id.into(),
            title: id.into(),
            subtitle: subtitle.into(),
            artists: Vec::new(),
            album: None,
            thumbnail: None,
            wide: false,
            duration_sec: None,
            explicit: false,
        }
    }

    fn shelf(items: Vec<Item>) -> Shelf {
        Shelf {
            title: String::new(),
            strapline: None,
            layout: Layout::Square,
            items,
            see_all: None,
        }
    }

    #[test]
    fn the_newest_album_wins_and_playlists_only_stand_in() {
        let shelves = [
            shelf(vec![
                item(Kind::Album, "old", "1997"),
                item(Kind::Album, "new", "Single • 2021"),
            ]),
            shelf(vec![item(Kind::Album, "same", "2021")]),
        ];
        assert_eq!(super::latest_release(&shelves).unwrap().id, "new");
        let lists = [shelf(vec![item(
            Kind::Playlist,
            "list",
            "Playlist • 2.5M views",
        )])];
        assert_eq!(super::latest_release(&lists).unwrap().id, "list");
        assert!(super::latest_release(&[]).is_none());
    }
}
