//! Library's Replay cards, as `cards.ts` in Ciel Desktop makes them.

use chrono::{Local, TimeZone};
use ciel_core::replay::{self, Period, Row, Summary, listening, thousands};
use slint::{ComponentHandle, ModelRc, VecModel};

use super::Screen;
use crate::{App, ReplayCard, ReplayCards};

/// The cards for all time, drawn when Library opens.
pub(super) fn cards(screen: &Screen, app: &App) {
    let kept = screen.replay.kept();
    let summary = replay::summarize(&kept.sessions, Period::All, Local::now());
    let since = kept
        .sessions
        .iter()
        .filter(|s| s.listened_ms > 0)
        .map(|s| s.started_at)
        .min()
        .and_then(|first| Local.timestamp_millis_opt(first).single())
        .map(|first| first.format("%m/%y").to_string());
    drop(kept);
    let view = app.global::<ReplayCards>();
    view.set_since(since.unwrap_or_default().into());
    view.set_cards(ModelRc::new(VecModel::from(made_cards(&summary))));
    #[cfg(any(windows, target_os = "macos"))]
    play_behind(screen);
}

/// The cards' moving background, started the first time Library opens; it rests while
/// Library is out of sight.
#[cfg(any(windows, target_os = "macos"))]
fn play_behind(screen: &Screen) {
    use std::sync::{Arc, OnceLock, atomic::AtomicBool};

    static STARTED: OnceLock<()> = OnceLock::new();
    if STARTED.set(()).is_err() {
        return;
    }
    let window = screen.window.clone();
    std::thread::spawn(move || {
        let clip = include_bytes!("../../assets/replay/cards.mp4");
        let on = Arc::new(AtomicBool::new(true));
        let played = super::motion::play(&window, super::apple::Spot::Cards, clip, &on);
        if let Err(problem) = played {
            eprintln!("replay cards: {problem:#}");
        }
    });
}

fn made_cards(summary: &Summary) -> Vec<ReplayCard> {
    if summary.total_ms == 0 {
        return Vec::new();
    }
    let plays = |n: u32| {
        format!(
            "{} {}",
            thousands(u64::from(n)),
            if n == 1 { "play" } else { "plays" }
        )
    };
    let card = |label: &str, value: &str, detail: String, story| ReplayCard {
        label: label.into(),
        value: value.into(),
        detail: detail.into(),
        story,
    };
    let subtitle = |row: &Row| row.subtitle.clone().unwrap_or_default();
    // The story's pages: intro, minutes, artists, songs, albums, habits, summary.
    let minutes = summary.total_ms / 60_000;
    let mut cards = vec![card(
        if minutes == 1 {
            "Minute of music"
        } else {
            "Minutes of music"
        },
        &thousands(minutes),
        format!(
            "{} · {}",
            plays(summary.plays),
            Period::All.label(Local::now())
        ),
        1,
    )];
    if let Some(song) = summary.songs.first() {
        cards.push(card(
            "Top song",
            &song.title,
            format!("{} · {}", subtitle(song), plays(song.plays)),
            3,
        ));
    }
    if let Some(artist) = summary.artists.first() {
        cards.push(card(
            "Top artist",
            &artist.title,
            format!("{} · {}", listening(artist.ms), plays(artist.plays)),
            2,
        ));
    }
    if let Some(album) = summary.albums.first() {
        cards.push(card(
            "Top album",
            &album.title,
            format!("{} · {}", subtitle(album), listening(album.ms)),
            4,
        ));
    }
    cards
}
