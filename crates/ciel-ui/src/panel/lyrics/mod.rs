//! The current song's lyrics, lit in time, under the provider picker.

mod data;
mod karaoke;
mod lines;
mod moment;
mod picker;

use ciel_core::lyrics::Source;
use dioxus::prelude::*;

use crate::{
    icons::Icon,
    panel::LyricsChoices,
    state::Heard,
    ui::{
        controls::PillLoader,
        motion::{Moving, Of},
    },
};

use crate::i18n::{fill, tr};
use karaoke::KaraokeNote;
use lines::Lines;
use picker::{Asked, Picker};

/// The song's Canvas, dimmed and blurred behind the panel's lines.
const CANVAS: &str = "absolute top-[-5%] left-[-5%] -z-1 size-[27.5%] origin-[0_0] scale-400 object-cover opacity-0 blur-[3px] transition-opacity duration-600 [mask-image:linear-gradient(to_bottom,rgb(0_0_0/1),rgb(0_0_0/0.85))] data-ready:opacity-85";
const FULL_SIZES: &str = "[--ciel-lyric-size:26px] min-[980px]:[--ciel-lyric-size:30px] min-[1320px]:[--ciel-lyric-size:36px] min-[1680px]:[--ciel-lyric-size:42px]";
const TOGGLE: &str = "grid size-9 place-items-center rounded-pill transition-[background-color,color,scale] active:scale-95 text-secondary hover:bg-quinary hover:text-primary aria-pressed:bg-quinary aria-pressed:text-primary";
const FOOTER: &str = "liquid-glass pointer-events-none absolute bottom-4 left-1/2 z-10 flex -translate-x-1/2 items-center gap-1 rounded-pill p-1 opacity-0 scale-[0.98] transition-[opacity,scale] duration-200 ease-in-out group-hover/panel:pointer-events-auto group-hover/panel:opacity-100 group-hover/panel:scale-100 [@media(hover:none)]:pointer-events-auto [@media(hover:none)]:opacity-100 [@media(hover:none)]:scale-100 focus-within:pointer-events-auto focus-within:opacity-100 focus-within:scale-100";

#[component]
pub fn Lyrics(
    /// The full-screen player's column: larger lines, no Canvas of its own.
    #[props(default)]
    full: bool,
) -> Element {
    let heard = use_context::<Heard>();
    let track = use_memo(move || heard.now.read().track.clone());
    let sounding = use_memo(move || heard.now.read().playing);
    let picked = use_signal(|| None::<Source>);
    let pronounce = use_signal(|| false);
    let translate = use_signal(|| false);
    let LyricsChoices(choices) = use_context();
    let settings = choices.read().clone();
    let asked = use_hook(Asked::default);
    let found = data::use_sheet(picked, asked.clone());
    let sheet = use_memo(move || found.read().clone().flatten());
    data::use_singable(sheet);
    let moment = data::use_moment(sheet);
    let under = data::use_under(sheet, pronounce, translate);

    let looking = found.read().is_none();
    let shown = sheet();
    let playing = track();
    // Do not show the previous song's lines while searching.
    let singable = shown
        .as_ref()
        .zip(playing.as_ref())
        .is_some_and(|(sheet, track)| sheet.words && sheet.id == track.video_id);
    let sizes = if full { FULL_SIZES } else { "" };
    rsx! {
        div {
            class: "am-root group/panel relative isolate flex min-h-0 flex-1 flex-col overflow-hidden {sizes}",
            "data-full": full.then_some("true"),
            if let Some(track) = playing.clone().filter(|_| !full) {
                Moving { key: "{track.video_id}", of: Of::Canvas(Box::new(track)), class: CANVAS, playing: sounding() }
            }
            Picker {
                current: shown.as_ref().map(|sheet| sheet.source),
                picked,
                asked: asked,
                sources: settings.enabled(),
                full,
                singable,
            }
            if singable {
                KaraokeNote {}
            }
            if playing.is_none() {
                Note { full, title: tr("No lyrics available"), detail: tr("Play a song to see its lyrics here.") }
            } else if looking {
                div { class: "flex flex-1 flex-col items-center justify-center",
                    PillLoader { size: 24 }
                }
            } else if let Some(sheet) = shown {
                div { class: "relative flex min-h-0 flex-1",
                    Lines {
                        sheet,
                        moment: moment(),
                        under: under.read().clone().unwrap_or_default(),
                        offset: settings.offset_ms,
                        full,
                    }
                    Footer { pronounce, translate }
                }
            } else if let Some(source) = picked() {
                Note {
                    full,
                    title: fill("Not on {0}", &[("0", &source.about().0)]),
                    detail: tr("This provider hasn’t got this song. Pick another, or Best available, in the list above."),
                }
            } else {
                Note {
                    full,
                    title: tr("No lyrics available"),
                    detail: tr("None of the lyric providers has this song. Try another in the list above."),
                }
            }
        }
    }
}

/// Pronounce and Translate, shown while the pointer is over the panel.
#[component]
fn Footer(pronounce: Signal<bool>, translate: Signal<bool>) -> Element {
    rsx! {
        div { class: FOOTER,
            button {
                class: TOGGLE, title: tr("Pronounce"), "aria-label": tr("Pronounce"),
                "aria-pressed": "{pronounce}",
                onclick: move |_| pronounce.toggle(),
                Icon { name: "QuoteBubble", size: 17 }
            }
            button {
                class: TOGGLE, title: tr("Translate"), "aria-label": tr("Translate"),
                "aria-pressed": "{translate}",
                onclick: move |_| translate.toggle(),
                Icon { name: "Character", size: 17 }
            }
        }
    }
}

/// Why there are no lines.
#[component]
fn Note(full: bool, title: String, detail: String) -> Element {
    let (outer, head) = if full {
        (
            "flex flex-1 flex-col items-center justify-center gap-2 px-6 text-center type-title-3 text-secondary",
            "type-title-1-emphasized text-primary",
        )
    } else {
        (
            "flex flex-1 flex-col items-center justify-center gap-2 px-6 pb-20 text-center type-[400_12px/16px] text-secondary",
            "type-[600_12px/16px]",
        )
    };
    rsx! {
        div { class: outer,
            p { class: head, "{title}" }
            p { "{detail}" }
        }
    }
}
