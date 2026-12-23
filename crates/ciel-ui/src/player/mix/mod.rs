//! The AutoMix overview: outgoing song on top, incoming below, and where they mix.

mod deck;
mod wave;

use std::{
    thread,
    time::{Duration, Instant},
};

use ciel_audio::automix::Style;
use ciel_runtime::player::{Overview, Side};
use dioxus::prelude::*;

use self::{
    deck::{BOX_END, BOX_START, DeckHeader, Decks, Header, Wave},
    wave::Stretch,
};
use crate::i18n::{fill, tr};
use crate::{
    state::{Heard, use_runtime},
    ui::toast::use_toasts,
};

/// Whether the overview is up.
#[derive(Clone, Copy)]
pub struct MixOpen(pub Signal<bool>);

/// How long to wait for a mix before saying there is none.
const PATIENCE: Duration = Duration::from_millis(2500);
const LOOK: Duration = Duration::from_millis(100);
const CARD: &str = "relative flex w-[min(480px,calc(100vw-32px))] animate-zoom flex-col items-center gap-3 rounded-[24px] bg-[#0D0D0D]/94 py-3.5 text-white shadow-[0_24px_64px_rgba(0,0,0,0.65)] ring-1 ring-white/10 backdrop-blur-2xl focus-visible:outline-none";

#[component]
pub fn MixDialog() -> Element {
    let MixOpen(open) = use_context();
    rsx! {
        if open() {
            Popup {}
        }
    }
}

/// What the two decks show, but for their waveforms.
#[derive(Clone, PartialEq)]
struct View {
    headers: [Header; 2],
    stretches: [(String, Stretch); 2],
    marks: Vec<f64>,
    progress: Option<f64>,
    chip: Option<String>,
    live: bool,
}

/// "16 Bars", or the seconds of a mix with no beat.
fn length(beats: u32, seconds: f64) -> String {
    let bars = (f64::from(beats) / 4.0).round().max(1.0);
    if beats == 0 {
        fill("{seconds} sec", &[("seconds", &seconds.round().max(1.0))])
    } else if bars == 1.0 {
        tr("1 Bar").into()
    } else {
        fill("{bars} Bars", &[("bars", &bars)])
    }
}

fn header(side: &Side, leaving: bool) -> Header {
    let known = side.song.as_deref();
    // The tempo at the mix point; a song can end at a different tempo than it starts.
    let bpm = known.and_then(|song| match leaving {
        true => song.as_outgoing().bpm,
        false => song.bpm,
    });
    let key = known.and_then(|song| song.camelot);
    let artists: Vec<&str> = side.track.artists.iter().map(|a| a.name.as_str()).collect();
    Header {
        title: side.track.title.clone(),
        artist: artists.join(", "),
        art: side.track.thumbnail.clone(),
        bpm,
        key: key.map(|k| (format!("{}{}", k.num, k.letter), wave::key_color(k))),
        seconds: side.seconds,
        analysing: known.is_none(),
    }
}

fn view(seen: &Overview) -> View {
    let picture = &seen.picture;
    let analysed = seen.out.song.is_some() && seen.inn.song.is_some();
    let stretch = |side: &Side, (from, to): (f64, f64), leaving| {
        let stretch = Stretch {
            from,
            to,
            seconds: side.seconds,
            leaving,
            swaps: picture.style != Style::Crossfade,
        };
        (side.track.video_id.clone(), stretch)
    };
    View {
        headers: [header(&seen.out, true), header(&seen.inn, false)],
        stretches: [
            stretch(&seen.out, picture.out, true),
            stretch(&seen.inn, picture.inn, false),
        ],
        marks: picture.marks.clone(),
        progress: seen.progress,
        chip: analysed.then(|| length(picture.beats, picture.out.1 - picture.out.0)),
        live: seen.live,
    }
}

#[component]
fn Popup() -> Element {
    let MixOpen(mut open) = use_context();
    let runtime = use_runtime();
    let toasts = use_toasts();
    let heard = use_context::<Heard>();
    let mut shown = use_signal(|| None::<View>);
    // What each deck picture shows (drawn or pending), and the picture.
    let mut waves = use_signal(|| [None::<((String, Stretch), Wave)>, None]);
    use_future(move || {
        let runtime = runtime.clone();
        async move {
            let opened = Instant::now();
            loop {
                let (sent, asked) = tokio::sync::oneshot::channel();
                runtime.player().overview(move |seen| {
                    let _ = sent.send(seen);
                });
                let Ok(seen) = asked.await else { break };
                let off = !heard.now.peek().automix;
                let held = shown.peek().as_ref().is_some_and(|view| view.live);
                // A mix that was seen playing stays until the overview closes.
                let seen = seen.filter(|seen| seen.live || !held);
                match seen {
                    Some(seen) => {
                        let next = view(&seen);
                        for (at, of) in next.stretches.iter().enumerate() {
                            // Not analysed yet: nothing to draw.
                            let drawn = waves.peek()[at].as_ref().is_some_and(|(k, _)| k == of);
                            if next.headers[at].analysing || drawn {
                                continue;
                            }
                            waves.write()[at] = Some((of.clone(), Wave::Waiting));
                            let art = next.headers[at].art.clone();
                            let (decode, of) = (seen.decoder(), of.clone());
                            let (sent, drawn) = tokio::sync::oneshot::channel();
                            thread::spawn(move || {
                                let palette = wave::palette(art.as_deref());
                                let wave = match decode(&of.0) {
                                    Ok(frames) => Wave::Drawn(of.1.draw(&frames, &palette)),
                                    Err(problem) => {
                                        eprintln!("automix overview: {}: {problem:#}", of.0);
                                        Wave::Flat(wave::css(palette[1]))
                                    }
                                };
                                let _ = sent.send((of, wave));
                            });
                            spawn(async move {
                                if let Ok((of, wave)) = drawn.await
                                    && waves.peek()[at].as_ref().is_some_and(|(k, _)| *k == of)
                                {
                                    waves.write()[at] = Some((of, wave));
                                }
                            });
                        }
                        if shown.peek().as_ref() != Some(&next) {
                            shown.set(Some(next));
                        }
                    }
                    None if held => {
                        if shown.peek().as_ref().is_some_and(|v| v.progress.is_some()) {
                            shown.write().as_mut().unwrap().progress = None;
                        }
                    }
                    None if off || opened.elapsed() > PATIENCE => {
                        toasts.say(tr("No Automix transition coming up"));
                        open.set(false);
                        break;
                    }
                    None => {}
                }
                tokio::time::sleep(LOOK).await;
            }
        }
    });
    let view = shown.read().clone();
    let pictures = waves.read().clone();
    let [leaving, coming] =
        [0, 1].map(|at| pictures[at].clone().map_or(Wave::Waiting, |(_, wave)| wave));
    let now = heard.now.read().track.clone();
    rsx! {
        div {
            class: "fixed inset-0 z-(--z-modal) grid place-items-center p-4",
            "data-modal": "true",
            onkeydown: move |event| {
                if event.key() == Key::Named(NamedKey::Escape) {
                    event.stop_propagation();
                    open.set(false);
                }
            },
            div { class: "absolute inset-0 animate-fade bg-black/60 backdrop-blur-[10px]", "aria-hidden": "true",
                onpointerdown: move |_| open.set(false),
            }
            div { class: CARD, role: "dialog", "aria-modal": "true", "aria-label": tr("Automix overview"), tabindex: "-1",
                onmounted: move |event| async move {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    let _ = event.set_focus(true).await;
                },
                if let Some(view) = view {
                    DeckHeader { deck: view.headers[0].clone() }
                    Decks { leaving, coming, marks: view.marks, progress: view.progress, chip: view.chip }
                    DeckHeader { deck: view.headers[1].clone() }
                } else {
                    DeckHeader {
                        deck: Header {
                            title: now.as_ref().map(|t| t.title.clone()).unwrap_or_default(),
                            art: now.as_ref().and_then(|t| t.thumbnail.clone()),
                            analysing: true,
                            ..Header::default()
                        },
                    }
                    div { class: "w-full", style: "height: {deck::AREA}px",
                        div { class: "mx-auto h-[268px] animate-pulse rounded-[14px] bg-[#1E1E1E]/85", style: "width: {(BOX_END - BOX_START) * 100.0}%" }
                    }
                    DeckHeader { deck: Header { analysing: true, ..Header::default() } }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::length;

    #[test]
    fn a_mix_is_told_in_bars_when_it_has_a_beat() {
        assert_eq!(length(64, 30.0), "16 Bars");
        assert_eq!(length(4, 2.0), "1 Bar");
        assert_eq!(length(0, 12.2), "12 sec");
    }
}
