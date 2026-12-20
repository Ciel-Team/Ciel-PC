//! Studio's page: a description read into a brief, the searches run away from the
//! window with the text model weighing them, and the draft played or saved.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use ciel_core::{
    player::{Source, SourceKind},
    replay,
    studio::{self, Brief, Curve, Draft, Taste},
};
use slint::ComponentHandle;

use super::{Screen, list, tell};
use crate::{Account, App, Pages, Studio as View, StudioRow, Toast, text_model};

#[derive(Default)]
struct Inner {
    brief: Option<Brief>,
    draft: Vec<Draft>,
    left_out: HashSet<String>,
}

#[derive(Clone)]
struct Studio {
    screen: Screen,
    inner: Arc<Mutex<Inner>>,
}

pub(super) fn join(app: &App, screen: &Screen) {
    let studio = Studio {
        screen: screen.clone(),
        inner: Arc::default(),
    };
    let view = app.global::<View>();
    view.set_understands(crate::models::installed(&[
        &crate::models::TEXT.file,
        &crate::models::WORDS,
    ]));
    let on = studio.clone();
    view.on_make(move |text| {
        let brief = studio::parse(&text);
        on.lock().brief = Some(brief);
        on.make();
    });
    let on = studio.clone();
    view.on_refill(move || on.make());
    let on = studio.clone();
    view.on_lock(move |at| {
        let mut inner = on.lock();
        if let Some(draft) = inner.draft.get_mut(at as usize) {
            draft.locked = !draft.locked;
        }
        on.show(&inner);
    });
    let on = studio.clone();
    view.on_remove(move |at| {
        let mut inner = on.lock();
        if (at as usize) < inner.draft.len() {
            let gone = inner.draft.remove(at as usize);
            inner.left_out.insert(gone.track.video_id);
        }
        on.show(&inner);
    });
    let on = studio.clone();
    view.on_play(move || on.play());
    let on = studio;
    view.on_save(move || on.save());
}

impl Studio {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn show(&self, inner: &Inner) {
        let app = self.screen.window.unwrap();
        let view = app.global::<View>();
        view.set_brief(inner.brief.as_ref().map(summary).unwrap_or_default().into());
        view.set_notes(
            inner
                .brief
                .as_ref()
                .map(|b| b.notes.join(" "))
                .unwrap_or_default()
                .into(),
        );
        view.set_signed_in(app.global::<Account>().get_signed_in());
        view.set_understands(crate::models::installed(&[
            &crate::models::TEXT.file,
            &crate::models::WORDS,
        ]));
        view.set_tracks(list(inner.draft.iter().map(|d| StudioRow {
            title: d.track.title.as_str().into(),
            artist: d.track.artist_line().into(),
            art: d.track.thumbnail.as_deref().unwrap_or_default().into(),
            reasons: d.reasons.join(" · ").into(),
            locked: d.locked,
        })));
    }

    fn make(&self) {
        let (brief, locked, left_out) = {
            let inner = self.lock();
            let Some(brief) = inner.brief.clone() else {
                return;
            };
            let locked: Vec<Draft> = inner.draft.iter().filter(|d| d.locked).cloned().collect();
            self.show(&inner);
            (brief, locked, inner.left_out.clone())
        };
        let app = self.screen.window.unwrap();
        let view = app.global::<View>();
        view.set_busy(true);
        view.set_status("Planning the searches…".into());
        let (window, inner, studio) =
            (self.screen.window.clone(), self.inner.clone(), self.clone());
        let taste = taste(self.screen.online.profile());
        self.screen.ask(
            move |youtube| {
                let progress = move |p: studio::Progress| {
                    let said = format!(
                        "Searched {} of {} · {} songs found",
                        p.searched, p.searches, p.found
                    );
                    let _ = window.upgrade_in_event_loop(move |app| {
                        app.global::<View>().set_status(said.into())
                    });
                };
                let scorer: studio::Scorer = &text_model::closeness;
                Ok(studio::generate(
                    youtube,
                    &brief,
                    &taste,
                    Some(scorer),
                    &locked,
                    &left_out,
                    &progress,
                ))
            },
            move |app, made| {
                let view = app.global::<View>();
                view.set_busy(false);
                let Ok(draft) = made else {
                    return tell(app, made.map(|_| ()));
                };
                let mut inner = inner.lock().unwrap_or_else(PoisonError::into_inner);
                let wanted = inner.brief.as_ref().map_or(0, |b| b.count);
                let short = wanted.saturating_sub(draft.len());
                view.set_status(match (draft.is_empty(), short) {
                    (true, _) => "Nothing turned up. Try other words, a genre or an artist.".into(),
                    (false, 0) => String::new().into(),
                    (false, short) => {
                        format!("{short} fewer than asked: the searches ran out.").into()
                    }
                });
                inner.draft = draft;
                studio.show(&inner);
            },
        );
    }

    fn play(&self) {
        let inner = self.lock();
        let tracks: Vec<_> = inner.draft.iter().map(|d| d.track.clone()).collect();
        if tracks.is_empty() {
            return;
        }
        let title = inner
            .brief
            .as_ref()
            .map_or_else(|| "Studio".to_owned(), |b| b.title.clone());
        let source = Source {
            title,
            kind: SourceKind::Playlist,
            id: None,
        };
        self.screen.songs.know(tracks.clone());
        self.screen
            .player
            .edit(move |queue, _| queue.play_list(tracks, 0, &source));
    }

    fn save(&self) {
        let inner = self.lock();
        let ids: Vec<String> = inner
            .draft
            .iter()
            .map(|d| d.track.video_id.clone())
            .collect();
        let title = inner
            .brief
            .as_ref()
            .map_or_else(|| "Studio".to_owned(), |b| b.title.clone());
        let about = inner
            .brief
            .as_ref()
            .map(|b| b.prompt.clone())
            .unwrap_or_default();
        let app = self.screen.window.unwrap();
        app.global::<Toast>()
            .invoke_say("Making the playlist…".into());
        self.screen.ask(
            move |youtube| youtube.create_playlist(&title, &about, &ids),
            |app, made| match made {
                Ok(id) => {
                    app.global::<Toast>().invoke_say("Playlist made".into());
                    app.global::<Pages>()
                        .invoke_open(format!("/playlist/VL{id}").into());
                }
                Err(problem) => tell(app, Err(problem)),
            },
        );
    }
}

/// What Replay knows: the songs played, and how much each artist is.
fn taste(profile: &std::path::Path) -> Taste {
    let sessions = replay::load(&profile.join("replay.jsonl"));
    let mut plays: HashMap<String, f32> = HashMap::new();
    for session in sessions.iter().filter(|s| s.counted) {
        let first = session.artist.split(',').next().unwrap_or_default();
        *plays.entry(studio::artist_key_of(first)).or_default() += 1.0;
    }
    let most = plays.values().copied().fold(1.0, f32::max);
    Taste {
        artists: plays
            .into_iter()
            .map(|(artist, n)| (artist, n / most))
            .collect(),
        known: sessions.into_iter().map(|s| s.video_id).collect(),
    }
}

/// The brief in one line: "50 songs · rainy, late-night drive · uk garage · builds up".
fn summary(brief: &Brief) -> String {
    let mut parts = vec![match brief.minutes {
        Some(minutes) => format!("About {minutes} minutes"),
        None => format!("{} songs", brief.count),
    }];
    parts.extend(
        [brief.moods.join(", "), brief.genres.join(", ")]
            .into_iter()
            .filter(|p| !p.is_empty()),
    );
    if !brief.seed_artists.is_empty() {
        parts.push(format!("like {}", brief.seed_artists.join(", ")));
    }
    if let Some(era) = &brief.era {
        parts.push(era.clone());
    }
    parts.extend(match brief.energy {
        Curve::Steady => None,
        Curve::Build => Some("builds up".to_owned()),
        Curve::Peak => Some("rises and falls".to_owned()),
        Curve::WindDown => Some("winds down".to_owned()),
    });
    let avoid: Vec<&String> = brief.avoid.iter().chain(&brief.avoid_artists).collect();
    if !avoid.is_empty() {
        parts.push(format!(
            "no {}",
            avoid
                .iter()
                .map(|a| a.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    format!("“{}”: {}", brief.title, parts.join(" · "))
}
