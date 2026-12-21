//! The Moods page: seven of Ciel's moods for now, each playing a mix.

use ciel_core::{
    moods::{self, ACTIVITIES, When},
    player::{Source, SourceKind},
};
use slint::ComponentHandle;

use super::{browse::Browse, list, mood_art, tell};
use crate::{App, Browse as View, Item, MenuRow, Shelf};

impl Browse {
    pub(super) fn show_moods(&self, app: &App) {
        let view = app.global::<View>();
        let activity = view.get_activity();
        let tiles = moods::suggested(now(), &activity, &countries())
            .into_iter()
            .map(mood_art::tile)
            .collect::<Vec<_>>();
        view.set_mood_shelf(Shelf {
            title: "Moods".into(),
            layout: "moods".into(),
            // The shelf only counts these; each tile draws itself.
            items: list(tiles.iter().map(|_| Item::default())),
            link: "/moods".into(),
            ..Shelf::default()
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

    pub(super) fn play_mood(&self, id: &str) {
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

/// The feed's countries, else this computer's: where the season is decided.
pub(super) fn countries() -> Vec<String> {
    let chosen = ciel_core::choices::feed_countries();
    if chosen.is_empty() {
        return ciel_platform::locale::country()
            .map(|(code, _)| code)
            .into_iter()
            .collect();
    }
    chosen
}

/// The time on this computer's clock.
pub(super) fn now() -> When {
    use chrono::{Datelike, Timelike};

    let now = chrono::Local::now();
    When {
        year: now.year(),
        month: now.month(),
        day: now.day(),
        weekday: now.weekday().num_days_from_sunday(),
        hour: now.hour(),
    }
}
