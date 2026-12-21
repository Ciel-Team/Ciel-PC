//! Home's "Picked for you" cards and its Recently Played, as today.
//!
//! shortcut: an artist collage shows one picture, until someone misses the other two.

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
use slint::ComponentHandle;

use super::{Screen, list, mood_art, song, tell};
use crate::{Account, Browse, Moving, Pages as View, PickCard, Shelf as ShelfRow};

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
        let on = picks.clone();
        app.global::<Moving>().on_pick(move |at| {
            let pick = on.get(at);
            let of = |kind| pick.as_ref().filter(|pick| pick.kind == kind);
            let release = of(PickKind::Release).map(|pick| (&*pick.title, &*pick.artist));
            let artist = of(PickKind::Artist).map(|pick| &*pick.title);
            on.screen.roll_pick(release, artist);
        });
        picks
    }

    /// Builds the cards from Home's first shelves, the history and up to three artists.
    pub(super) fn show(&self, shelves: Vec<Shelf>) {
        let app = self.screen.window.unwrap();
        let signed_in = app.global::<Account>().get_signed_in();
        let activity = app.global::<Browse>().get_activity().to_string();
        let saved = self
            .screen
            .online
            .store()
            .settings
            .get(super::starter::KEY)
            .cloned();
        let mut chosen: Vec<String> = saved
            .iter()
            .filter_map(|saved| saved.as_array())
            .flatten()
            .filter_map(|artist| artist["browseId"].as_str().map(str::to_owned))
            .collect();
        // A different few of them lead each time.
        fastrand::shuffle(&mut chosen);
        let (shown, songs) = (self.shown.clone(), self.screen.songs.clone());
        self.screen.ask(
            move |youtube| {
                let history = match signed_in {
                    true => youtube
                        .library(Library::Recent)
                        .map(|page| recent(page.data.tracks)),
                    false => Ok(Vec::new()),
                };
                // The cards can do without it.
                let history = history.unwrap_or_else(|problem| {
                    eprintln!("history: {problem:#}");
                    Vec::new()
                });
                let ids = picks::artists(&history, &chosen, &shelves);
                // All at once: six pages one after another hold Home up.
                let artists: Vec<_> = std::thread::scope(|scope| {
                    let asked: Vec<_> = ids
                        .iter()
                        .map(|id| scope.spawn(|| youtube.artist(id).ok()))
                        .collect();
                    asked
                        .into_iter()
                        .filter_map(|a| a.join().ok().flatten())
                        .collect()
                });
                let mood =
                    moods::suggested(super::moods::now(), &activity, &super::moods::countries())[0];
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

    fn get(&self, at: i32) -> Option<Pick> {
        let shown = self.shown.lock().unwrap_or_else(PoisonError::into_inner);
        shown.get(at as usize).cloned()
    }

    fn play(&self, at: i32) {
        let Some(pick) = self.get(at) else { return };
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
    PickCard {
        eyebrow: pick.eyebrow.as_str().into(),
        title: pick.title.as_str().into(),
        subtitle: pick.subtitle.as_str().into(),
        art: pick.image.as_deref().unwrap_or_default().into(),
        mood: pick.mood.map(mood_art::tile).unwrap_or_default(),
        station: match pick.kind {
            PickKind::Personal => "personal",
            PickKind::Discovery => "discovery",
            _ => "",
        }
        .into(),
        branded: !matches!(
            pick.kind,
            PickKind::Release | PickKind::Artist | PickKind::Mix
        ),
    }
}
