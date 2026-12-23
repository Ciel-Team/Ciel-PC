//! Active and failed downloads at the top of the Downloads page.

use dioxus::prelude::*;

use crate::i18n::{fill, tr};
use crate::{
    icons::Icon,
    state::use_runtime,
    ui::{
        downloading::{Downloading, Ring, song},
        toast::use_toasts,
    },
};

const PILL: &str = "rounded-pill bg-quaternary px-2.5 py-1 type-caption-1";

#[component]
pub fn Strip() -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let Downloading(queue) = use_context();
    let queue = queue.read().clone();
    if queue.active.is_empty() && queue.batches.is_empty() && queue.failed.is_empty() {
        return rsx! {};
    }
    let running = queue.active.len() + queue.batches.len();
    let failures = match queue.failed.len() {
        0 => String::new(),
        count => format!(" · {}", fill("{count} failed", &[("count", &count)])),
    };
    rsx! {
        section { "aria-label": tr("Active downloads"), class: "mx-(--body-gutter) mb-6 overflow-hidden rounded-[14px] bg-quinary shadow-[0_4px_20px_rgb(0_0_0/0.14)] ring-1 ring-white/10",
            div { class: "flex items-center justify-between border-b border-divider px-4 py-2.5 type-subhead-emphasized uppercase tracking-[0.08em] text-secondary",
                span { {tr("Active Queue")} }
                span { class: "tabular-nums", {fill("{running} running", &[("running", &running)]) + &failures} }
            }
            div { class: "divide-y divide-divider",
                for batch in queue.batches.clone() {
                    div { key: "{batch.id}", class: "flex items-center gap-3 px-4 py-2.5",
                        span { class: "text-primary", Ring { fraction: batch.fraction(&queue.active), size: 20, stop: true } }
                        div { class: "min-w-0 flex-1",
                            div { class: "truncate type-body-emphasized text-primary", "{batch.title}" }
                            div { class: "type-caption-1 text-secondary tabular-nums", {fill("Album · {completed} of {total} songs", &[("completed", &batch.completed), ("total", &batch.total)])} }
                        }
                        if batch.fraction(&queue.active) > 0.0 {
                            span { class: "type-caption-1 font-semibold text-primary tabular-nums", {format!("{:.0}%", batch.fraction(&queue.active) * 100.0)} }
                        }
                        button {
                            r#type: "button",
                            class: "rounded-pill bg-quaternary px-3 py-1 type-caption-1 font-semibold text-primary hover:brightness-125",
                            onclick: {
                                let (runtime, id) = (runtime.clone(), batch.id);
                                move |_| runtime.downloading().cancel_album(&id)
                            },
                            {tr("Cancel")}
                        }
                    }
                }
                for one in queue.active.clone() {
                    div { key: "{one.track.video_id}", class: "flex items-center gap-3 px-4 py-2.5",
                        span { class: "text-primary", Ring { fraction: one.fraction, size: 18, stop: true } }
                        div { class: "min-w-0 flex-1",
                            div { class: "truncate type-body text-primary", "{one.track.title}" }
                            if !one.track.artists.is_empty() {
                                div { class: "truncate type-caption-1 text-secondary", "{one.track.artist_line()}" }
                            }
                        }
                        span { class: "type-caption-1 font-semibold text-primary tabular-nums",
                            if one.fraction > 0.0 { {format!("{:.0}%", one.fraction * 100.0)} } else { "…" }
                        }
                        button {
                            r#type: "button",
                            class: "{PILL} text-primary hover:brightness-125",
                            "aria-label": fill("Cancel {title}", &[("title", &one.track.title)]),
                            onclick: {
                                let (runtime, id) = (runtime.clone(), one.track.video_id);
                                move |_| runtime.downloading().cancel(&id)
                            },
                            {tr("Cancel")}
                        }
                    }
                }
                for track in queue.failed.clone() {
                    div { key: "{track.video_id}", class: "flex items-center gap-3 px-4 py-2.5",
                        Icon { name: "ExclamationmarkCircle", size: 17, class: "shrink-0 text-red" }
                        div { class: "min-w-0 flex-1",
                            div { class: "truncate type-body text-primary", "{track.title}" }
                            div { class: "truncate type-caption-1 text-red", {tr("Download failed")} }
                        }
                        button {
                            r#type: "button",
                            class: "{PILL} text-secondary hover:text-primary",
                            onclick: {
                                let (runtime, id) = (runtime.clone(), track.video_id.clone());
                                move |_| runtime.downloading().dismiss(&id)
                            },
                            {tr("Dismiss")}
                        }
                        button {
                            r#type: "button",
                            class: "{PILL} font-semibold text-primary hover:brightness-125",
                            onclick: {
                                let (runtime, track) = (runtime.clone(), track);
                                move |_| song(runtime.clone(), track.clone(), toasts)
                            },
                            {tr("Retry")}
                        }
                    }
                }
            }
        }
    }
}
