//! Which providers are asked, and how far the lyrics are moved, kept as 2.x keeps them.

use ciel_core::{
    lyrics::{Settings, Source},
    store::JsonFile,
};
use serde_json::{Value, json};
use slint::ComponentHandle;

use super::{Desk, list, load, show_sources, step};
use crate::{App, Lyric, Provider};

const KEY: &str = "lyrics";

pub(in crate::screens) fn read(file: &JsonFile) -> Settings {
    let saved = file.get(KEY).cloned().unwrap_or_default();
    serde_json::from_value::<Settings>(saved)
        .unwrap_or_default()
        .complete()
}

/// Keeps 2.x's entries that aren't used yet.
fn keep(settings: &Settings, file: &mut JsonFile) {
    let mut all = file.get(KEY).cloned().unwrap_or(json!({}));
    if let (Some(all), Value::Object(ours)) = (all.as_object_mut(), json!(settings)) {
        all.extend(ours);
    }
    file.set(KEY, all);
}

fn offset(milliseconds: f64) -> String {
    if milliseconds == 0.0 {
        return String::new();
    }
    format!("{:+.1} s", milliseconds / 1000.0)
}

fn show(app: &App, settings: &Settings) {
    let view = app.global::<Lyric>();
    view.set_prefer_words(settings.prefer_syllables);
    view.set_offset(offset(settings.offset_ms).into());
    view.set_providers(list(settings.order.iter().map(|source| {
        let (name, detail) = source.about();
        Provider {
            name: name.into(),
            detail: detail.into(),
            on: !settings.disabled.contains(source),
        }
    })));
}

/// Changes the settings, saves them and shows them.
fn set(on: &Desk, change: impl FnOnce(&mut Settings)) {
    let app = on.screen.window.unwrap();
    let mut lyrics = on.lyrics();
    change(&mut lyrics.settings);
    show(&app, &lyrics.settings);
    show_sources(&app, &lyrics);
    let mut store = on.screen.online.store();
    keep(&lyrics.settings, &mut store.settings);
    if let Err(problem) = store.settings.save() {
        eprintln!("lyric settings: {problem:#}");
    }
}

pub(super) fn join(app: &App, desk: &Desk) {
    show(app, &desk.lyrics().settings);
    let view = app.global::<Lyric>();
    /// A change to who is asked, so the song is asked about again.
    macro_rules! on {
        ($button:ident, |$settings:ident $(, $value:ident)*| $does:expr) => {
            let on = desk.clone();
            view.$button(move |$($value),*| {
                set(&on, |$settings| $does);
                load(&on, true);
            });
        };
    }
    on!(on_turn, |settings, row| {
        if let Some(source) = settings.order.get(row as usize).copied() {
            let before = settings.disabled.len();
            settings.disabled.retain(|off| *off != source);
            if settings.disabled.len() == before {
                settings.disabled.push(source);
            }
        }
    });
    on!(on_move, |settings, row, by| {
        if let Some(source) = settings.order.get(row as usize).copied() {
            settings.shift(source, by as isize);
        }
    });
    on!(on_toggle_prefer_words, |settings| {
        settings.prefer_syllables = !settings.prefer_syllables;
    });
    on!(on_restore, |settings| {
        settings.order = Source::ALL.into();
        settings.disabled.clear();
        settings.prefer_syllables = false;
    });

    let on = desk.clone();
    view.on_shift(move |by| {
        set(&on, |settings| {
            settings.offset_ms = match by {
                0 => 0.0,
                by => (settings.offset_ms + f64::from(by))
                    .clamp(-Settings::MOST_OFFSET, Settings::MOST_OFFSET),
            };
        });
        step(&on);
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn writes_the_offset_with_its_sign() {
        let shown = [0.0, 300.0, -1500.0].map(super::offset);
        assert_eq!(shown, ["", "+0.3 s", "-1.5 s"]);
    }
}
