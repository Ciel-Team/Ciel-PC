//! The lyrics providers: turn each on or off and set the order.

use ciel_core::lyrics::{Settings, Source};
use dioxus::prelude::*;
use serde_json::json;

use super::kit::LiquidSwitch;
use crate::i18n::{fill, tr};
use crate::{icons::Icon, panel::LyricsChoices, state::use_runtime};

const ROW: &str = "flex items-center justify-between gap-4 px-4 py-3 transition-colors duration-150 hover:bg-white/[0.03] [&+&]:border-t-[0.5px] [&+&]:border-t-divider";
const MOVE: &str = "grid size-7 flex-none place-items-center rounded-full text-secondary transition-colors duration-100 enabled:hover:bg-quaternary enabled:hover:text-primary disabled:opacity-30";

#[component]
pub fn LyricSources(onclose: EventHandler<()>) -> Element {
    let runtime = use_runtime();
    let LyricsChoices(mut settings) = use_context();
    let keep = use_callback(move |to: Settings| {
        runtime.online().keep(Settings::KEY, json!(to));
        settings.set(to);
    });
    let now = settings.read().clone();
    let edit = use_callback(move |edit: Box<dyn FnOnce(&mut Settings)>| {
        let mut to = settings.peek().clone();
        edit(&mut to);
        keep.call(to);
    });
    let last = now.order.len().saturating_sub(1);
    rsx! {
        div {
            class: "fixed z-(--z-modal) grid animate-fade place-items-center bg-scrim pt-12",
            style: "inset: 0; margin: 0; width: 100%; height: 100%; max-width: none; max-height: none; border: 0; padding-inline: 0; padding-bottom: 0",
            "data-modal": "true",
            onclick: move |_| onclose.call(()),
            onkeydown: move |event| {
                if event.key() == Key::Named(NamedKey::Escape) {
                    event.stop_propagation();
                    onclose.call(());
                }
            },
            div {
                class: "flex max-h-[min(720px,calc(100vh-48px))] w-[min(540px,calc(100vw-32px))] animate-zoom flex-col rounded-[20px] border-[0.5px] border-vibrant-divider bg-page shadow-[0_24px_64px_var(--dialogShadowColor)]",
                role: "dialog",
                "aria-modal": "true",
                "aria-label": tr("Lyric settings"),
                onclick: move |event| event.stop_propagation(),
                header { class: "flex items-center justify-between border-b-[0.5px] border-divider px-5 py-4",
                    h2 { class: "type-title-2-emphasized", {tr("Lyric Sources")} }
                    button {
                        class: "grid size-[30px] place-items-center rounded-full bg-quaternary text-secondary transition-colors duration-100 hover:bg-tertiary/30 hover:text-primary",
                        "aria-label": tr("Close"),
                        // It has to be on the page and raised before it can take focus.
                        onmounted: move |event| async move {
                            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                            let _ = event.set_focus(true).await;
                        },
                        onclick: move |_| onclose.call(()),
                        Icon { name: "Xmark", size: 16 }
                    }
                }
                div { class: "overflow-y-auto px-5 pt-4 pb-5",
                    h3 { class: "mx-1 mt-0 mb-1.5 type-subhead-emphasized uppercase tracking-[0.06em] text-secondary",
                        {tr("Providers")}
                    }
                    p { class: "mx-1 mb-2.5 type-callout text-secondary",
                        {tr("Asked all at once; the first in this order with word-timed lyrics wins.")}
                    }
                    ol { class: "overflow-hidden rounded-[14px] bg-quinary ring-1 ring-white/10",
                        for (at, source) in now.order.clone().into_iter().enumerate() {
                            li { key: "{source.about().0}", class: ROW,
                                span { class: "flex min-w-0 flex-1 flex-col gap-0.5",
                                    span { class: "type-body-emphasized", "{source.about().0}" }
                                    span { class: "type-callout text-secondary", "{source.about().1}" }
                                }
                                div { class: "flex flex-none items-center gap-3",
                                    span { class: "flex flex-none items-center gap-0.5",
                                        button {
                                            r#type: "button",
                                            class: MOVE,
                                            "aria-label": fill("Move {0} up", &[("0", &source.about().0)]),
                                            disabled: at == 0,
                                            onclick: move |_| edit.call(Box::new(move |s| s.shift(source, -1))),
                                            Icon { name: "ArrowUp", size: 14 }
                                        }
                                        button {
                                            r#type: "button",
                                            class: MOVE,
                                            "aria-label": fill("Move {0} down", &[("0", &source.about().0)]),
                                            disabled: at == last,
                                            onclick: move |_| edit.call(Box::new(move |s| s.shift(source, 1))),
                                            Icon { name: "ArrowDown", size: 14 }
                                        }
                                    }
                                    LiquidSwitch {
                                        label: source.about().0,
                                        checked: !now.disabled.contains(&source),
                                        onchange: move |on| edit.call(Box::new(move |s| turn(s, source, on))),
                                    }
                                }
                            }
                        }
                    }
                    div { class: "mt-4 flex justify-end",
                        button {
                            r#type: "button",
                            class: "rounded-pill px-3 py-1.5 type-callout-emphasized text-key transition-colors hover:bg-quinary",
                            onclick: move |_| {
                                let offset_ms = settings.peek().offset_ms;
                                keep.call(Settings { offset_ms, ..Settings::default() });
                            },
                            {tr("Restore Defaults")}
                        }
                    }
                }
            }
        }
    }
}

fn turn(settings: &mut Settings, source: Source, on: bool) {
    settings.disabled.retain(|d| *d != source);
    if !on {
        settings.disabled.push(source);
    }
}
