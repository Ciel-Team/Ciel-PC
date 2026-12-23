//! The lyric lines: the current one stays in view and its words fill as they are sung.

use std::{collections::HashMap, rc::Rc, sync::Arc, time::Duration};

use ciel_core::lyrics::Word;
use dioxus::prelude::*;

use crate::state::use_runtime;

use super::moment::{Moment, Sheet};

#[component]
pub fn Lines(
    sheet: ReadSignal<Arc<Sheet>>,
    moment: ReadSignal<Moment>,
    under: ReadSignal<Rc<HashMap<usize, Vec<String>>>>,
    offset: f64,
    full: bool,
) -> Element {
    let runtime = use_runtime();
    let mut rows = use_signal(HashMap::<usize, Rc<MountedData>>::new);
    let line = use_memo(move || moment.read().line);
    // After manual scrolling, leave it there for a while with all lines readable.
    let mut free = use_signal(|| false);
    let mut scrolls = use_signal(|| 0_u32);
    use_effect(move || {
        let (at, free) = (line(), free());
        let Some(row) = at.and_then(|at| rows.peek().get(&at).cloned()) else {
            return;
        };
        if free {
            return;
        }
        // The stylesheet decides how far from the top the line rests.
        spawn(async move {
            let _ = row.scroll_to(ScrollBehavior::Smooth).await;
        });
    });
    let sheet = sheet();
    let now = moment();
    let state = if now.playing { "running" } else { "paused" };
    rsx! {
        div {
            class: "am-lyrics",
            "data-plain": (!sheet.timed).then_some("true"),
            "data-full": full.then_some("true"),
            "data-free": free().then_some("true"),
            onwheel: move |_| {
                free.set(true);
                let this = *scrolls.peek() + 1;
                scrolls.set(this);
                spawn(async move {
                    tokio::time::sleep(Duration::from_secs(3)).await;
                    if *scrolls.peek() == this {
                        free.set(false);
                    }
                });
            },
            for (place, (words, span)) in sheet.lines.iter().zip(&sheet.spans).enumerate() {
                if words.is_gap() {
                    div {
                        key: "{sheet.id}-{place}",
                        class: "am-gap",
                        "data-step": step(place, now.line),
                        onmounted: move |event| {
                            rows.write().insert(place, event.data());
                        },
                        if now.line == Some(place) {
                            // Three dots, filling one after another over the gap.
                            for dot in 0..3_i64 {
                                {
                                    let each = ((span.to - span.from) / 3).max(1);
                                    let delay = span.from + each * dot - now.at;
                                    rsx! {
                                        span {
                                            key: "{now.edition}-{dot}",
                                            class: "am-dot",
                                            style: "animation-duration: {each}ms; animation-delay: {delay}ms; animation-play-state: {state}",
                                        }
                                    }
                                }
                            }
                        }
                    }
                } else {
                    button {
                        key: "{sheet.id}-{place}",
                        class: "am-line",
                        dir: "auto",
                        "data-step": step(place, now.line),
                        "data-right": words.right.then_some("true"),
                        disabled: !sheet.timed,
                        onmounted: move |event| {
                            rows.write().insert(place, event.data());
                        },
                        onclick: {
                            let (runtime, to) = (runtime.clone(), (span.from as f64 + offset).max(0.0) / 1000.0);
                            move |_| runtime.player().seek(to)
                        },
                        span { class: "am-box",
                            if now.line == Some(place) && !words.words.is_empty() {
                                {sung(&words.words, now)}
                            } else {
                                "{words.text}"
                            }
                            if let Some(answer) = words.backing.as_ref() {
                                span { class: "am-backing",
                                    if now.line == Some(place) && !answer.words.is_empty() {
                                        {sung(&answer.words, now)}
                                    } else {
                                        "{answer.text}"
                                    }
                                }
                            }
                            for (n, text) in under.read().get(&place).into_iter().flatten().enumerate() {
                                span { key: "{n}", class: "am-under", "{text}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// A line's distance from the current one, as the styles use it. Before the first line
/// starts, it counts as next.
fn step(place: usize, current: Option<usize>) -> &'static str {
    match place as i64 - current.map_or(-1, |at| at as i64) {
        0 => "0",
        1 => "1",
        -1 => "-1",
        2 => "2",
        -2 => "-2",
        3 => "3",
        -3 => "-3",
        _ => "far",
    }
}

/// Each syllable fills while it is sung. CSS animates it, so nothing is redrawn.
fn sung(words: &[Word], now: Moment) -> Element {
    let state = if now.playing { "running" } else { "paused" };
    rsx! {
        span { key: "{now.edition}",
            for (w, word) in words.iter().enumerate() {
                span { key: "{w}", class: "am-word",
                    for (p, part) in word.0.iter().enumerate() {
                        span {
                            key: "{p}",
                            class: "am-syl",
                            style: "animation-duration: {(part.to - part.from).max(1)}ms; \
                                    animation-delay: {part.from - now.at}ms; animation-play-state: {state}",
                            "{part.text}"
                        }
                    }
                }
                " "
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_count_from_the_one_being_sung() {
        assert_eq!(step(4, Some(4)), "0");
        assert_eq!(step(3, Some(4)), "-1");
        assert_eq!(step(9, Some(4)), "far");
        assert_eq!(step(0, None), "1");
    }
}
