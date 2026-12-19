//! Home's "Picked for you" cards and its Recently Played, as today.
//!
//! shortcut: the cards hold still and an artist collage shows one picture; motion comes in phase 5.

use std::{
    collections::HashSet,
    sync::{Arc, Mutex, PoisonError},
};

use ciel_core::{
    model::{Shelf, Track},
    moods,
    picks::{self, Pick, PickKind},
    player::{Source, SourceKind},
    youtube::Library,
};
use slint::{ComponentHandle, Image};

use super::{Screen, list, mood_art, song, tell};
use crate::{Account, Browse, Pages as View, PickCard, Shelf as ShelfRow};

#[derive(Clone)]
pub(super) struct Picks {
    screen: Screen,
    shown: Arc<Mutex<Vec<Pick>>>,
}

impl Picks {
    pub(super) fn join(screen: &Screen) -> Self {
        let picks = Self {
            screen: screen.clone(),
            shown: Arc::default(),
        };
        let on = picks.clone();
        let app = screen.window.unwrap();
        app.global::<View>().on_play_pick(move |at| on.play(at));
        picks
    }

    /// Builds the cards from Home's first shelves, the history and up to three artists.
    pub(super) fn show(&self, shelves: Vec<Shelf>) {
        let app = self.screen.window.unwrap();
        let signed_in = app.global::<Account>().get_signed_in();
        let activity = app.global::<Browse>().get_activity().to_string();
        let (shown, songs) = (self.shown.clone(), self.screen.songs.clone());
        self.screen.ask(
            move |youtube| {
                let history = match signed_in {
                    true => recent(youtube.library(Library::Recent)?.data.tracks),
                    false => Vec::new(),
                };
                let ids = picks::artists(&history, &shelves);
                let artists: Vec<_> = ids
                    .iter()
                    .filter_map(|id| youtube.artist(id).ok())
                    .collect();
                let mood = moods::suggested(super::moods::now(), &activity)[0];
                anyhow::Ok((picks::build(&shelves, &history, &artists, mood), history))
            },
            move |app, built| {
                let Ok((built, history)) = built else { return };
                let view = app.global::<View>();
                songs.know(history.clone());
                view.set_recent(ShelfRow {
                    title: "Recently Played".into(),
                    layout: "tracks".into(),
                    items: list(history.iter().map(song)),
                    link: "/library/recent".into(),
                    ..ShelfRow::default()
                });
                view.set_picks(list(built.iter().map(card)));
                *shown.lock().unwrap_or_else(PoisonError::into_inner) = built;
            },
        );
    }

    fn play(&self, at: i32) {
        let Some(pick) = self
            .shown
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(at as usize)
            .cloned()
        else {
            return;
        };
        let app = self.screen.window.unwrap();
        let view = app.global::<View>();
        if pick.kind == PickKind::Release {
            let id = pick.id.unwrap_or_default();
            return view.invoke_open(format!("/album/{id}").into());
        }
        if view.get_starting_pick() >= 0 {
            return;
        }
        view.set_starting_pick(at);
        let (player, songs) = (self.screen.player.clone(), self.screen.songs.clone());
        let source = Source {
            title: pick.title.clone(),
            kind: if pick.kind == PickKind::Artist {
                SourceKind::Artist
            } else {
                SourceKind::Radio
            },
            id: pick.mood.map(|mood| mood.id.to_owned()).or(pick.id.clone()),
        };
        self.screen.ask(
            move |youtube| picks::tracks(youtube, &pick),
            move |app, tracks| {
                app.global::<View>().set_starting_pick(-1);
                let tracks = match tracks {
                    Ok(tracks) => tracks,
                    Err(problem) => return tell(app, Err(problem)),
                };
                songs.know(tracks.clone());
                player.edit(move |queue, _| queue.play_list(tracks, 0, &source));
            },
        );
    }
}

/// The first 20 songs played, each once.
fn recent(tracks: Vec<Track>) -> Vec<Track> {
    let mut seen = HashSet::new();
    tracks
        .into_iter()
        .filter(|t| seen.insert(t.video_id.clone()))
        .take(20)
        .collect()
}

fn card(pick: &Pick) -> PickCard {
    let drawn = match (pick.kind, pick.mood) {
        (_, Some(mood)) => Some(mood_art::svg(mood)),
        (PickKind::Personal | PickKind::Discovery, _) => {
            Some(mood_art::station(pick.kind == PickKind::Discovery))
        }
        _ => None,
    };
    PickCard {
        eyebrow: pick.eyebrow.as_str().into(),
        title: pick.title.as_str().into(),
        subtitle: pick.subtitle.as_str().into(),
        art: pick.image.as_deref().unwrap_or_default().into(),
        drawn: drawn
            .and_then(|svg| Image::load_from_svg_data(svg.as_bytes()).ok())
            .unwrap_or_default(),
        branded: !matches!(
            pick.kind,
            PickKind::Release | PickKind::Artist | PickKind::Mix
        ),
    }
}
