//! The mini player's panel above the controls: queue or lyrics.

use std::sync::Arc;

use ciel_core::lyrics::{Finder, Query};
use dioxus::prelude::*;

use crate::i18n::{fill, tr};
use crate::{
    panel::LyricsChoices,
    state::{Heard, use_runtime},
};

/// Scrolls the current row to the middle.
const FOLLOW: &str = r#"
const box = document.querySelector('.mini-panel-scroll');
const item = box?.querySelector('[data-active="true"]');
if (item) box.scrollTo({ top: item.offsetTop - (box.clientHeight - item.offsetHeight) / 2, behavior: 'smooth' });
"#;

/// The most the list holds, from the song playing.
const MOST: usize = 200;

#[component]
pub(super) fn QueueList() -> Element {
    let runtime = use_runtime();
    let queue = use_context::<Heard>().queue;
    let (entries, at) = queue.read().clone();
    use_effect(move || {
        queue.read();
        document::eval(FOLLOW);
    });
    rsx! {
        section { class: "mini-panel", "aria-label": tr("Queue"),
            h2 { {tr("Up next")} }
            div { class: "mini-panel-scroll",
                if entries.is_empty() {
                    p { class: "mini-panel-empty", {tr("Your queue is empty")} }
                }
                for (place, entry) in entries.into_iter().enumerate().skip(at).take(MOST) {
                    button { key: "{entry.id}", class: "mini-queue-item", "data-active": "{place == at}",
                        "aria-label": fill("Play {title}", &[("title", &entry.track.title)]),
                        onclick: {
                            let runtime = runtime.clone();
                            move |_| runtime.jump(place)
                        },
                        span { class: "mini-queue-number", if place == at { "▶" } else { "{place + 1}" } }
                        span { class: "mini-queue-text",
                            strong { "{entry.track.title}" }
                            small { "{entry.track.artist_line()}" }
                        }
                    }
                }
            }
        }
    }
}

#[derive(Clone, PartialEq)]
struct Words {
    timed: bool,
    /// When each line starts, in milliseconds, and its words.
    lines: Vec<(i64, String)>,
}

/// The current line: the last one that has started.
fn current(lines: &[(i64, String)], millis: f64) -> Option<usize> {
    let started = lines.iter().enumerate();
    let started = started.filter(|(_, (from, _))| *from as f64 <= millis.max(0.0));
    started.max_by_key(|(_, (from, _))| *from).map(|(at, _)| at)
}

#[component]
pub(super) fn Lines() -> Element {
    let runtime = use_runtime();
    let heard = use_context::<Heard>();
    let finder = use_context::<Arc<Finder>>();
    let LyricsChoices(choices) = use_context();
    let settings = choices.read().clone();
    let offset = settings.offset_ms;
    let track = use_memo(move || heard.now.read().track.clone());
    // `None` while they are being looked for.
    let found = use_resource({
        let runtime = runtime.clone();
        move || {
            let track = track();
            let (online, finder) = (runtime.online().clone(), finder.clone());
            let (phones, settings) = (runtime.connect().clone(), settings.clone());
            async move {
                let track = track?;
                let words = tokio::task::spawn_blocking(move || {
                    let query = Query::new(&track);
                    let found = phones.lyrics(&query).or_else(|| {
                        finder.find(
                            online.youtube().ok().as_ref(),
                            query,
                            settings.enabled(),
                            settings.prefer_syllables,
                            Arc::new(|_, _| {}),
                        )
                    })?;
                    let timed = found.timed();
                    let lines = found.lines.into_iter().map(|line| (line.from, line.text));
                    Some(Words {
                        timed,
                        lines: lines.collect(),
                    })
                });
                words.await.ok().flatten()
            }
        }
    });
    let at = use_memo(move || {
        let millis = f64::from(heard.now.read().position) * 1000.0 - offset;
        match &*found.read() {
            Some(Some(words)) if words.timed => current(&words.lines, millis),
            _ => None,
        }
    });
    use_effect(move || {
        at();
        document::eval(FOLLOW);
    });
    let body = match &*found.read() {
        None => rsx! { p { class: "mini-panel-empty", {tr("Loading lyrics…")} } },
        Some(None) => {
            rsx! { p { class: "mini-panel-empty", {tr("No lyrics found for this song")} } }
        }
        Some(Some(words)) => {
            let lines = words.lines.iter().enumerate();
            let timed = words.timed;
            rsx! {
                for (place, (from, text)) in lines.filter(|(_, (_, text))| !text.is_empty()) {
                    if timed {
                        button { key: "{place}", class: "mini-lyric-line", "data-active": "{at() == Some(place)}",
                            onclick: {
                                let runtime = runtime.clone();
                                let millis = (*from as f64 + offset).max(0.0);
                                move |_| runtime.player().seek(millis / 1000.0)
                            },
                            "{text}"
                        }
                    } else {
                        p { key: "{place}", class: "mini-lyric-line", "{text}" }
                    }
                }
            }
        }
    };
    rsx! {
        section { class: "mini-panel", "aria-label": tr("Lyrics"),
            h2 { {tr("Lyrics")} }
            div { class: "mini-panel-scroll", {body} }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_sung_is_the_latest_that_started() {
        let lines = [(1000, "a".to_owned()), (3000, "b".to_owned())];
        assert_eq!(current(&lines, 500.0), None);
        assert_eq!(current(&lines, 1000.0), Some(0));
        assert_eq!(current(&lines, 9000.0), Some(1));
    }
}
