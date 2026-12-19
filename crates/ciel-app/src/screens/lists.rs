//! An album page: what it shows and what its buttons play.

use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicU32, Ordering::Relaxed},
};

use ciel_core::{
    model::{ListPage, Named, Track},
    player::{Queue, Source, SourceKind},
};
use slint::ComponentHandle;

use super::{Screen, list, pages::shelf, song};
use crate::{App, ListInfo, Lists as View, Named as NamedRow};

#[derive(Clone)]
pub struct Lists {
    screen: Screen,
    open: Arc<Mutex<Option<ListPage>>>,
    /// Counts pages asked for, so a slow answer never covers a newer page.
    asked: Arc<AtomicU32>,
}

impl Lists {
    pub fn join(app: &App, screen: &Screen) -> Self {
        let lists = Self {
            screen: screen.clone(),
            open: Arc::default(),
            asked: Arc::default(),
        };
        let view = app.global::<View>();
        let on = lists.clone();
        view.on_play(move |at| {
            on.play(move |queue, tracks, source| queue.play_list(tracks, at as usize, source))
        });
        let on = lists.clone();
        view.on_shuffle(move || on.play(Queue::shuffle_list));
        let on = lists.clone();
        view.on_save(move || on.save());
        let on = lists.clone();
        view.on_retry(move || {
            let page = on
                .screen
                .window
                .unwrap()
                .global::<crate::Pages>()
                .get_page();
            on.show(&page);
        });
        lists
    }

    /// Loads the album a page address names, if it names one.
    pub fn show(&self, page: &str) {
        let Some(id) = page.strip_prefix("/album/") else {
            return;
        };
        let app = self.screen.window.unwrap();
        let view = app.global::<View>();
        view.set_loading(true);
        view.set_problem("".into());
        view.set_info(ListInfo::default());
        view.set_songs(list([]));
        view.set_more(list([]));
        *self.open.lock().unwrap_or_else(PoisonError::into_inner) = None;
        let number = self.asked.fetch_add(1, Relaxed) + 1;
        let (lists, id) = (self.clone(), id.to_owned());
        self.screen.ask(
            move |youtube| youtube.album(&id),
            move |app, album| {
                if lists.asked.load(Relaxed) != number {
                    return;
                }
                let view = app.global::<View>();
                view.set_loading(false);
                match album {
                    Ok(album) => lists.fill(&view, with_album_credits(album)),
                    Err(problem) => view.set_problem(format!("{problem:#}").into()),
                }
            },
        );
    }

    fn fill(&self, view: &View<'_>, album: ListPage) {
        self.screen.songs.know(album.tracks.clone());
        view.set_info(info(&album));
        view.set_songs(list(album.tracks.iter().map(song)));
        view.set_more(list(album.more.iter().map(shelf)));
        *self.open.lock().unwrap_or_else(PoisonError::into_inner) = Some(album);
    }

    fn play(
        &self,
        start: impl FnOnce(&mut Queue, Vec<Track>, &Source) -> ciel_core::player::Move + Send + 'static,
    ) {
        let open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(album) = open.as_ref() else { return };
        let (tracks, source) = (album.tracks.clone(), source(album));
        self.screen
            .player
            .edit(move |queue, _| start(queue, tracks, &source));
    }

    fn save(&self) {
        let open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(saved) = open.as_ref().and_then(|album| album.library.clone()) else {
            return;
        };
        drop(open);
        let app = self.screen.window.unwrap();
        let view = app.global::<View>();
        let mut info = view.get_info();
        info.saved = !saved.saved;
        view.set_info(info.clone());
        let open = self.open.clone();
        self.screen.ask(
            move |youtube| youtube.set_saved(&saved.playlist_id, !saved.saved),
            move |app, done| match done {
                Ok(()) => {
                    let mut open = open.lock().unwrap_or_else(PoisonError::into_inner);
                    if let Some(library) = open.as_mut().and_then(|album| album.library.as_mut()) {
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

fn source(album: &ListPage) -> Source {
    Source {
        title: album.title.clone(),
        kind: SourceKind::Album,
        id: Some(album.id.clone()),
    }
}

fn info(album: &ListPage) -> ListInfo {
    let artists = album.artists.iter().map(|artist| NamedRow {
        name: artist.name.as_str().into(),
        page: artist
            .id
            .as_ref()
            .map(|id| format!("/artist/{id}"))
            .unwrap_or_default()
            .into(),
    });
    let names: Vec<&str> = album.artists.iter().map(|a| a.name.as_str()).collect();
    let footer = [album.subtitle.clone(), album.meta.clone(), names.join(", ")];
    let line: Vec<&str> = [&album.subtitle, &album.meta]
        .into_iter()
        .map(String::as_str)
        .filter(|s| !s.is_empty())
        .collect();
    ListInfo {
        title: album.title.as_str().into(),
        artists: list(artists),
        line: line.join(" · ").into(),
        description: album.description.as_deref().unwrap_or_default().into(),
        art: album.thumbnail.as_deref().unwrap_or_default().into(),
        explicit: album.explicit,
        footer: list(
            footer
                .into_iter()
                .filter(|line| !line.is_empty())
                .map(Into::into),
        ),
        can_save: album.library.is_some(),
        saved: album.library.as_ref().is_some_and(|saved| saved.saved),
    }
}

#[cfg(test)]
mod tests {
    use ciel_core::model::{ListPage, Named, Track};

    #[test]
    fn album_songs_take_the_albums_artist_and_cover() {
        let album = ListPage {
            id: "MPREb_1".into(),
            title: "Blue Hour".into(),
            subtitle: String::new(),
            meta: String::new(),
            description: None,
            thumbnail: Some("cover".into()),
            artists: vec![Named {
                name: "Mira Vale".into(),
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
        assert_eq!(track.artist_line(), "Mira Vale");
        assert_eq!(track.thumbnail.as_deref(), Some("cover"));
        assert_eq!(
            track.album.as_ref().map(|a| a.name.as_str()),
            Some("Blue Hour")
        );
    }
}
