//! The lyrics of the song playing: finding them, and keeping them in step.

mod settings;
mod timing;

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
    time::Instant,
};

use ciel_core::lyrics::{
    Change, Finder, Found, Line, Query, Settings, Source, State, Word, change,
};
use slint::{ComponentHandle, Model, SharedString};
use timing::{Span, Steady};

use super::{Screen, list};
use crate::{App, Lyric, MenuRow, Music, SungWord, Syllable, Toast, Verse};

#[derive(Default)]
struct Lyrics {
    settings: Settings,
    /// The provider picked by hand for a song, until Ciel closes.
    picked: HashMap<String, Source>,
    /// The song asked about last, how many times anything was asked, and the answers.
    song: String,
    asked: usize,
    answers: HashMap<Source, State>,
    /// The song whose lines are on screen, which is the last one while the next loads.
    shown: String,
    lines: Vec<Line>,
    spans: Vec<Span>,
    steady: Steady,
}

#[derive(Clone)]
struct Desk {
    screen: Screen,
    finder: Arc<Finder>,
    lyrics: Arc<Mutex<Lyrics>>,
}

impl Desk {
    fn lyrics(&self) -> MutexGuard<'_, Lyrics> {
        self.lyrics.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub(super) fn join(app: &App, screen: &Screen) {
    let desk = Desk {
        screen: screen.clone(),
        finder: Arc::default(),
        lyrics: Arc::default(),
    };
    desk.lyrics().settings = Settings::read(&screen.online.store().settings);
    let view = app.global::<Lyric>();
    /// Gives a button its own handle.
    macro_rules! on {
        ($button:ident, |$on:ident $(, $value:ident)*| $does:expr) => {
            let $on = desk.clone();
            view.$button(move |$($value),*| $does);
        };
    }
    on!(on_load, |on| load(&on, false));
    on!(on_step, |on| step(&on));
    on!(on_seek, |on, to| {
        let offset = on.lyrics().settings.offset_ms;
        let to = (f64::from(to) + offset).max(0.0) / 1000.0;
        on.screen.player.seek(to);
    });
    on!(on_pick, |on, name| {
        let mut lyrics = on.lyrics();
        let song = lyrics.song.clone();
        match source(&name) {
            Some(source) => lyrics.picked.insert(song, source),
            None => lyrics.picked.remove(&song),
        };
        drop(lyrics);
        load(&on, true);
    });
    on!(on_toggle_pronounce, |on| turn(&on, Change::Pronounce));
    on!(on_toggle_translate, |on| turn(&on, Change::Translate));
    settings::join(app, &desk);
}

fn name(source: Source) -> SharedString {
    source.about().0.into()
}

fn source(name: &str) -> Option<Source> {
    Source::ALL
        .into_iter()
        .find(|source| source.about().0 == name)
}

/// Asks for the playing song's lyrics; `again` when the choice of providers changed.
fn load(on: &Desk, again: bool) {
    let app = on.screen.window.unwrap();
    let now = app.global::<Music>().get_now();
    let id = now.item.id.to_string();
    let mut lyrics = on.lyrics();
    if lyrics.song == id && !again {
        return;
    }
    let view = app.global::<Lyric>();
    if lyrics.song != id {
        lyrics.answers.clear();
    }
    lyrics.song = id.clone();
    lyrics.asked += 1;
    let Some(track) = on.screen.songs.get(&id) else {
        view.set_state("".into());
        return;
    };
    let mut query = Query::new(&track);
    if query.seconds == 0.0 {
        query.seconds = now.duration.into();
    }
    let picked = lyrics.picked.get(&id).copied();
    let sources = picked.map_or_else(|| lyrics.settings.enabled(), |picked| vec![picked]);
    let (asked, words) = (lyrics.asked, lyrics.settings.prefer_syllables);
    view.set_state("loading".into());
    view.set_source(picked.map(name).unwrap_or_default());
    show_sources(&app, &lyrics);
    drop(lyrics);

    let on = on.clone();
    thread::spawn(move || {
        let youtube = on.screen.online.youtube().ok();
        let teller = on.clone();
        let tell = Arc::new(move |source, state| {
            let on = teller.clone();
            let _ = teller.screen.window.upgrade_in_event_loop(move |app| {
                let mut lyrics = on.lyrics();
                if lyrics.asked == asked {
                    lyrics.answers.insert(source, state);
                    show_sources(&app, &lyrics);
                }
            });
        });
        // As 2.x: a connected phone's own lookup first, unless a source was picked.
        let phone = picked
            .is_none()
            .then(|| super::connect::phone::lyrics_of(&on.screen.connect, &query))
            .flatten();
        let found = phone.or_else(|| {
            on.finder
                .find(youtube.as_ref(), query, sources, words, tell)
        });
        let window = on.screen.window.clone();
        let _ = window.upgrade_in_event_loop(move |app| {
            if on.lyrics().asked == asked {
                show(&app, &on, found);
            }
        });
    });
}

fn show(app: &App, on: &Desk, found: Option<Found>) {
    let view = app.global::<Lyric>();
    let mut lyrics = on.lyrics();
    lyrics.shown = lyrics.song.clone();
    lyrics.steady = Steady::default();
    let Some(found) = found else {
        let picked = lyrics.picked.contains_key(&lyrics.song);
        view.set_state(if picked { "not-here" } else { "missing" }.into());
        (lyrics.lines, lyrics.spans) = Default::default();
        view.set_verses(list([]));
        view.set_singable(false);
        on.screen.player.set_singable(None);
        return;
    };
    let (timed, words) = (found.timed(), found.by_words());
    (lyrics.lines, lyrics.spans) = timing::arrange(found.lines).into_iter().unzip();
    let lines = lyrics.lines.iter().zip(&lyrics.spans);
    view.set_verses(list(lines.map(|(line, span)| verse(line, *span))));
    view.set_lit(list(lyrics.lines.iter().map(|_| false)));
    view.set_focus(-1);
    view.set_timed(timed);
    view.set_singable(words);
    on.screen
        .player
        .set_singable(words.then(|| lyrics.song.clone()));
    view.set_source(name(found.source));
    view.set_state("found".into());
    lyrics.answers.insert(found.source, State::Found);
    show_sources(app, &lyrics);
    drop(lyrics);
    step(on);
    // Last, so the lines already have their places.
    view.set_edition(view.get_edition() + 1);
    for how in [Change::Pronounce, Change::Translate] {
        if is_on(app, how) {
            fill(on, how);
        }
    }
}

fn verse(line: &Line, span: Span) -> Verse {
    let words = |words: &[Word]| {
        list(words.iter().map(|word| SungWord {
            parts: list(word.0.iter().map(|part| Syllable {
                text: part.text.as_str().into(),
                from: part.from as i32,
                to: part.to as i32,
            })),
        }))
    };
    let answer = line.backing.as_deref();
    Verse {
        from: span.from as i32,
        to: span.to as i32,
        gap: line.is_gap(),
        right: line.right,
        text: line.text.as_str().into(),
        words: words(&line.words),
        answer: answer.map_or("", |answer| &answer.text).into(),
        answer_words: words(answer.map_or(&[], |answer| &answer.words)),
        ..Verse::default()
    }
}

/// Each time the window draws: the moment in the song, and the lines that go with it.
fn step(on: &Desk) {
    let Some((id, seconds, playing)) = on.screen.player.clock.now() else {
        return;
    };
    let mut lyrics = on.lyrics();
    if lyrics.shown != id || lyrics.lines.is_empty() {
        return;
    }
    let heard = seconds * 1000.0 - lyrics.settings.offset_ms;
    let app = on.screen.window.unwrap();
    let speed = app.global::<crate::Sound>().get_speed().into();
    let now = lyrics.steady.step(Instant::now(), heard, playing, speed) as i64;
    let view = app.global::<Lyric>();
    if !view.get_timed() {
        return;
    }
    view.set_time(now as i32);
    let focus = timing::focus(&lyrics.spans, now).map_or(-1, |at| at as i32);
    if view.get_focus() != focus {
        view.set_focus(focus);
    }
    let lit = view.get_lit();
    for (i, span) in lyrics.spans.iter().enumerate() {
        let sung = (span.from..span.to).contains(&now);
        if lit.row_data(i) != Some(sung) {
            lit.set_row_data(i, sung);
        }
    }
}

/// The menu of providers, with what each has said about this song.
fn show_sources(app: &App, lyrics: &Lyrics) {
    let picked = lyrics.picked.get(&lyrics.song).copied();
    let row = |id: &str, text: &str, checked: bool| MenuRow {
        id: id.into(),
        text: text.into(),
        checked,
        ..MenuRow::default()
    };
    let kind = |kind: &str, text: &str| MenuRow {
        kind: kind.into(),
        text: text.into(),
        ..MenuRow::default()
    };
    let mut rows = vec![
        row("best", "Best available", picked.is_none()),
        kind("line", ""),
        kind("heading", "Providers"),
    ];
    rows.extend(lyrics.settings.enabled().into_iter().map(|source| {
        let mark = match lyrics.answers.get(&source) {
            Some(State::Asked) => "…",
            Some(State::Found) => "✓",
            Some(State::Missing) => "–",
            None => "",
        };
        let name = source.about().0;
        MenuRow {
            trailing: mark.into(),
            ..row(name, name, picked == Some(source))
        }
    }));
    rows.push(kind("line", ""));
    rows.push(row("settings", "Lyric Settings…", false));
    app.global::<Lyric>().set_sources(list(rows));
}

fn is_on(app: &App, how: Change) -> bool {
    let view = app.global::<Lyric>();
    match how {
        Change::Pronounce => view.get_pronounce(),
        Change::Translate => view.get_translate(),
    }
}

fn set_on(app: &App, how: Change, on: bool) {
    let view = app.global::<Lyric>();
    match how {
        Change::Pronounce => view.set_pronounce(on),
        Change::Translate => view.set_translate(on),
    }
}

fn turn(on: &Desk, how: Change) {
    let app = on.screen.window.unwrap();
    set_on(&app, how, !is_on(&app, how));
    if is_on(&app, how) {
        fill(on, how);
    }
}

/// Puts the changed words under the lines, unless other lyrics came meanwhile.
fn fill(on: &Desk, how: Change) {
    let lyrics = on.lyrics();
    let (asked, on) = (lyrics.asked, on.clone());
    let lines: Vec<String> = lyrics.lines.iter().map(|line| line.text.clone()).collect();
    drop(lyrics);
    thread::spawn(move || {
        let changed = change(&lines, how);
        let window = on.screen.window.clone();
        let _ = window.upgrade_in_event_loop(move |app| {
            if on.lyrics().asked != asked {
                return;
            }
            let changed = changed.unwrap_or_else(|problem| {
                set_on(&app, how, false);
                let toast = app.global::<Toast>();
                toast.invoke_say(format!("{problem:#}").into());
                Vec::new()
            });
            let verses = app.global::<Lyric>().get_verses();
            for (i, text) in changed.into_iter().enumerate() {
                if let Some(mut verse) = verses.row_data(i) {
                    match how {
                        Change::Pronounce => verse.pronounced = text.into(),
                        Change::Translate => verse.translated = text.into(),
                    }
                    verses.set_row_data(i, verse);
                }
            }
        });
    });
}
