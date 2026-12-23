//! One deck: the song name and its waveform, with the gold volume fader over it.

use crate::i18n::fill;
use dioxus::prelude::*;

pub const AREA: f64 = 288.0;
pub const WIDE: f64 = 480.0;
const DECK: f64 = 110.0;
const TOP: f64 = 16.0;
const BOTTOM: f64 = AREA - 34.0 - DECK;
/// Where the blend starts and ends, as fractions of the picture width.
pub const BOX_START: f64 = super::wave::CONTEXT / (1.0 + 2.0 * super::wave::CONTEXT);
pub const BOX_END: f64 = 1.0 - BOX_START;
const FRAME: &str = "#3A9BDC";
const FADER: &str = "#F2C230";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Header {
    pub title: String,
    pub artist: String,
    pub art: Option<String>,
    pub bpm: Option<f64>,
    /// The musical key (Camelot code) and its colour.
    pub key: Option<(String, String)>,
    pub seconds: f64,
    /// Nothing is known about it yet.
    pub analysing: bool,
}

/// What one deck shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Wave {
    /// Being analysed or decoded.
    Waiting,
    Drawn(String),
    /// The audio could not be loaded: draw a flat line.
    Flat(String),
}

fn length(seconds: f64) -> Option<String> {
    (seconds > 0.0).then(|| {
        let total = seconds as u64;
        format!("{:02}:{:02}", total / 60, total % 60)
    })
}

#[component]
pub fn DeckHeader(deck: Header) -> Element {
    let unknown = deck.title.is_empty() && deck.analysing;
    let time = length(deck.seconds);
    rsx! {
        div { class: "flex w-full items-center gap-3 px-3.5",
            if unknown {
                div { class: "size-[46px] flex-none animate-pulse rounded-[6px] bg-white/10" }
            } else if let Some(art) = deck.art {
                img { src: "{art}", alt: "", referrerpolicy: "no-referrer", class: "size-[46px] flex-none rounded-[6px] bg-white/8 object-cover" }
            } else {
                div { class: "size-[46px] flex-none rounded-[6px] bg-white/8" }
            }
            div { class: "min-w-0 flex-1",
                if unknown {
                    div { class: "h-[15px] w-[62%] animate-pulse rounded-[4px] bg-white/12" }
                    div { class: "mt-1.5 h-3 w-[38%] animate-pulse rounded-[4px] bg-white/10" }
                } else {
                    div { class: "truncate text-[16px] leading-[20px] font-semibold text-white", "{deck.title}" }
                    div { class: "mt-0.5 truncate text-[13px] leading-[17px] text-white/55", "{deck.artist}" }
                }
            }
            if deck.analysing {
                div { class: "flex flex-none flex-col items-end",
                    div { class: "h-[13px] w-12 animate-pulse rounded-[4px] bg-white/12" }
                    div { class: "mt-1.5 flex items-center gap-2",
                        div { class: "h-[15px] w-6 animate-pulse rounded-[4px] bg-white/10" }
                        if let Some(time) = time {
                            span { class: "text-[13px] tabular-nums text-white/55", "{time}" }
                        }
                    }
                }
            } else {
                div { class: "flex flex-none flex-col items-end",
                    if let Some(bpm) = deck.bpm {
                        div { class: "text-[13px] leading-[17px] font-medium tabular-nums text-white", {fill("{round} bpm", &[("round", &bpm.round())])} }
                    }
                    div { class: "mt-1 flex items-center gap-2",
                        if let Some((code, color)) = deck.key {
                            span { class: "rounded-[4px] px-[5px] py-px text-[11px] leading-[14px] font-bold text-[#151515]", style: "background-color: {color}", "{code}" }
                        }
                        if let Some(time) = time {
                            span { class: "text-[13px] leading-[17px] tabular-nums text-white/55", "{time}" }
                        }
                    }
                }
            }
        }
    }
}

/// The fader height during the blend: equal power, falling for the outgoing song.
fn fader(leaving: bool, top: f64) -> String {
    let (floor, centre) = (top + DECK, top + DECK / 2.0);
    let (left, width) = (WIDE * BOX_START, WIDE * (BOX_END - BOX_START));
    (0..64)
        .map(|i| {
            let t = f64::from(i) / 63.0;
            let (rising, falling) = (t * std::f64::consts::FRAC_PI_2).sin_cos();
            let level = if leaving { falling } else { rising };
            let (x, y) = (left + width * t, floor - (floor - centre) * level);
            format!("{x:.1},{y:.1}")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn deck(wave: Wave, marks: &[f64], leaving: bool) -> Element {
    let top = if leaving { TOP } else { BOTTOM };
    let (floor, centre) = (top + DECK, top + DECK / 2.0);
    let (left, right) = (WIDE * BOX_START, WIDE * BOX_END);
    let frame = if leaving {
        format!("M{left},{top} H{right} V{floor}")
    } else {
        format!("M{left},{floor} V{top} H{right}")
    };
    let curve = fader(leaving, top);
    rsx! {
        for (at, mark) in marks.iter().enumerate() {
            line {
                key: "{at}",
                x1: "{left + (right - left) * mark}",
                x2: "{left + (right - left) * mark}",
                y1: "{top}",
                y2: "{floor}",
                stroke: if at % 4 == 0 { "rgba(255,255,255,0.14)" } else { "rgba(255,255,255,0.06)" },
                stroke_width: "1",
                "vector-effect": "non-scaling-stroke",
            }
        }
        match wave {
            Wave::Drawn(png) => rsx! {
                image { href: "{png}", x: "0", y: "{top}", width: "{WIDE}", height: "{DECK}", "preserveAspectRatio": "none" }
            },
            Wave::Waiting => rsx! {
                g { fill: "url(#ciel-mix-sweep)",
                    for index in 0..120_u32 {
                        {
                            let shape = 0.22 + 0.5 * (f64::from(index) * 0.37).sin().abs() * (f64::from(index) * 0.113).cos().abs();
                            let extent = DECK / 2.0 * 0.86 * shape;
                            rsx! {
                                rect { key: "{index}", x: "{index * 4}", y: "{centre - extent}", width: "2", height: "{extent * 2.0}", rx: "1" }
                            }
                        }
                    }
                }
            },
            Wave::Flat(color) => rsx! {
                line { x1: "0", x2: "{WIDE}", y1: "{centre}", y2: "{centre}", stroke: "{color}", stroke_opacity: "0.35", stroke_width: "1" }
            },
        }
        path { d: "{frame}", fill: "none", stroke: FRAME, stroke_width: "2.5", stroke_linejoin: "round", "vector-effect": "non-scaling-stroke" }
        polyline { points: "{curve}", fill: "none", stroke: FADER, stroke_width: "2.5", stroke_linejoin: "round", "vector-effect": "non-scaling-stroke" }
    }
}

/// Both decks, the line where the mix has got to, and how long the mix is.
#[component]
pub fn Decks(
    leaving: Wave,
    coming: Wave,
    marks: Vec<f64>,
    progress: Option<f64>,
    /// "16 Bars"; nothing while either song is still being analysed.
    chip: Option<String>,
) -> Element {
    let middle = (BOX_START + BOX_END) / 2.0 * 100.0;
    let (left, width) = (BOX_START * 100.0, (BOX_END - BOX_START) * 100.0);
    let head = progress.map(|p| WIDE * (BOX_START + (BOX_END - BOX_START) * p));
    rsx! {
        div { class: "relative w-full", style: "height: {AREA}px",
            div { class: "pointer-events-none absolute top-0 rounded-[14px] bg-[#1E1E1E]/85", "aria-hidden": "true",
                style: "left: {left}%; width: {width}%; height: {AREA - 20.0}px",
            }
            svg { class: "relative block size-full", view_box: "0 0 {WIDE} {AREA}", "preserveAspectRatio": "none",
                defs {
                    linearGradient { id: "ciel-mix-sweep", "gradientUnits": "userSpaceOnUse", x1: "-240", x2: "0",
                        stop { offset: "0", stop_color: "white", stop_opacity: "0.08" }
                        stop { offset: "0.5", stop_color: "white", stop_opacity: "0.18" }
                        stop { offset: "1", stop_color: "white", stop_opacity: "0.08" }
                        animate { "attributeName": "x1", from: "-240", to: "720", dur: "1.4s", "repeatCount": "indefinite" }
                        animate { "attributeName": "x2", from: "0", to: "960", dur: "1.4s", "repeatCount": "indefinite" }
                    }
                }
                {deck(leaving, &marks, true)}
                {deck(coming, &marks, false)}
                if let Some(x) = head {
                    line { x1: "{x}", x2: "{x}", y1: "{TOP - 6.0}", y2: "{BOTTOM + DECK + 6.0}", stroke: "rgba(255,255,255,0.9)", stroke_width: "1.5", "vector-effect": "non-scaling-stroke" }
                }
            }
            div { class: "absolute bottom-0 -translate-x-1/2 rounded-[14px] bg-[#2A2A2A] px-3 py-1.5 text-[13px] leading-[17px] font-medium text-white",
                style: "left: {middle}%",
                if let Some(chip) = chip {
                    "{chip}"
                } else {
                    div { class: "h-[13px] w-11 animate-pulse rounded-[4px] bg-white/15" }
                }
            }
        }
    }
}
