//! The Audio Pipeline popup, opened by the quality badge.

mod model;
mod signal;

use dioxus::prelude::*;

pub use model::{Quality, facts, quality};

use self::model::{Accent, Heard as Path, Row, exclusive, stages, subtitle};
use crate::i18n::tr;
use crate::{
    icons::Icon,
    state::{Heard, use_runtime},
};

/// Whether the popup is up.
#[derive(Clone, Copy)]
pub struct PipelineOpen(pub Signal<bool>);

const CARD: &str = "relative flex w-[min(350px,calc(100vw-32px))] animate-zoom flex-col overflow-hidden rounded-[26px] border border-white/22 bg-[rgba(24,24,28,0.58)] bg-[linear-gradient(180deg,rgba(255,255,255,0.10)_0%,rgba(255,255,255,0.02)_38%,rgba(0,0,0,0.06)_100%)] text-white shadow-[inset_0_0.5px_0_rgba(255,255,255,0.35),0_24px_64px_rgba(0,0,0,0.52)] [backdrop-filter:blur(28px)_saturate(180%)]";

#[component]
pub fn PipelineDialog() -> Element {
    let PipelineOpen(open) = use_context();
    rsx! {
        if open() {
            Popup {}
        }
    }
}

/// What the player and the output are doing now.
fn heard(speakers: Option<String>) -> Path {
    let runtime = use_runtime();
    let now = use_context::<Heard>().now.read().clone();
    let lab = ciel_runtime::player::read_lab(&runtime.online().store());
    let effects = [
        (lab.equalizer, tr("Equalizer")),
        (lab.spatial, tr("Spatial")),
        (lab.eight_d, "8D"),
        (lab.reverb, tr("Reverb")),
    ];
    Path {
        stream: facts(&now.stream),
        exclusive: exclusive(&runtime.player().output.get()),
        speakers,
        volume: (now.volume * 100.0).round() as u32,
        muted: now.muted,
        crossfade: now.crossfade,
        automix: now.automix.then_some(now.automix_bars),
        mixing: now.mixing,
        karaoke: now.karaoke,
        effects: effects
            .iter()
            .filter(|(on, _)| *on)
            .map(|(_, name)| *name)
            .collect(),
    }
}

/// A row and its value's colour.
fn toned(row: Row) -> (Row, &'static str) {
    let tone = match row.accent {
        Accent::Good => "text-emerald-300/95",
        Accent::Muted => "text-white/75",
        Accent::Plain => "text-white/95",
    };
    (row, tone)
}

#[component]
fn Popup() -> Element {
    let PipelineOpen(mut open) = use_context();
    let speakers = use_hook(ciel_audio::default_speakers);
    let path = heard(speakers);
    let playing = use_context::<Heard>().now.read().playing;
    let runtime = use_runtime();
    let song = use_context::<Heard>().now.read().track.clone();
    let upgrading = song.is_some_and(|track| runtime.online().upgrading(&track.video_id));
    let line = subtitle(path.stream.as_ref(), upgrading);
    let stages = stages(&path);
    let count = stages.len();
    use_effect(|| {
        document::eval(signal::SCRIPT);
    });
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
            // The dim and blur sit beside the card, not around it, so the card has
            // something of its own to blur.
            div { class: "absolute inset-0 animate-fade bg-black/32 backdrop-blur-[10px] backdrop-saturate-[120%]",
                "aria-hidden": "true",
                onpointerdown: move |_| open.set(false),
            }
            div { class: CARD, role: "dialog", "aria-modal": "true", "aria-label": tr("Audio Pipeline"),
                div { class: "px-5 pt-4 pb-3 text-center",
                    h2 { class: "text-[17px] leading-[22px] font-bold tracking-[-0.01em] text-white", {tr("Audio Pipeline")} }
                    p { class: "mt-1 truncate text-[13px] leading-[18px] text-white/75", "{line}" }
                }
                div { class: "relative", "data-pipeline-wrap": "true",
                    div { class: "max-h-[min(430px,calc(100vh-190px))] overflow-x-hidden overflow-y-auto overscroll-contain pt-2 pb-3 [scrollbar-width:none] [&::-webkit-scrollbar]:hidden",
                        div { class: "relative overflow-hidden", "data-pipeline-host": "true", "data-playing": playing.then_some("true"),
                            canvas { "aria-hidden": "true", class: "pointer-events-none absolute top-0 left-0 z-0" }
                            for (at, stage) in stages.into_iter().enumerate() {
                                div { key: "{stage.title}", class: "relative z-10",
                                    div { class: "relative flex items-start pr-4 pl-[54px]",
                                        div { class: "pointer-events-none absolute top-0 left-4 flex size-6 items-center justify-center text-white",
                                            style: "opacity: 0.8",
                                            "data-pipeline-icon": "true",
                                            Icon { name: stage.icon, size: 13 }
                                        }
                                        div { class: "min-w-0 flex-1",
                                            div { class: "flex h-6 items-center",
                                                span { class: "text-[11px] font-semibold tracking-[0.06em] uppercase",
                                                    style: "color: rgba(255, 255, 255, 0.65)",
                                                    "data-pipeline-title": "true",
                                                    {tr(stage.title)}
                                                }
                                            }
                                            div { class: "mt-1.5 flex flex-col gap-0.5",
                                                for (row, tone) in stage.rows.into_iter().map(toned) {
                                                    div { key: "{row.label}", class: "flex items-baseline justify-between gap-3 py-[2px] text-[12px] leading-[17px]",
                                                        span { class: "shrink-0 text-white/58", {tr(row.label)} }
                                                        span { class: "min-w-0 text-right font-medium tabular-nums [overflow-wrap:anywhere] {tone}", "{row.value}" }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    if at + 1 < count {
                                        div { class: "my-3 mr-4 ml-[54px] h-px bg-white/12" }
                                    }
                                }
                            }
                        }
                    }
                    div { "data-pipeline-scrollbar-track": "true", "aria-hidden": "true",
                        class: "group/sb absolute inset-y-2 right-1.5 z-20 flex w-2.5 justify-end transition-opacity duration-180 ease-in-out pointer-events-none opacity-0",
                        div { "data-pipeline-scrollbar-thumb": "true",
                            class: "self-start shrink-0 rounded-pill will-change-transform transition-colors duration-150 ease-in-out w-1.5 bg-white/30 group-hover/sb:bg-white/55",
                        }
                    }
                }
                div { class: "h-px bg-white/16" }
                button {
                    r#type: "button",
                    class: "w-full cursor-pointer py-3.5 text-[16px] leading-[22px] font-semibold text-white transition-colors hover:bg-white/8 focus-visible:bg-white/10 focus-visible:outline-none active:bg-white/12",
                    onmounted: move |event| async move {
                        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                        let _ = event.set_focus(true).await;
                    },
                    onclick: move |_| open.set(false),
                    {tr("Done")}
                }
            }
        }
    }
}
