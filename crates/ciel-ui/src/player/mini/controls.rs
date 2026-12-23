//! Below the cover: song name, position, playback and volume.

use dioxus::{desktop::window, prelude::*};

use super::{super::buttons::minutes_seconds, Main, MiniMode, keep, place};
use crate::i18n::tr;
use crate::{icons::Icon, panel::Side, state::use_runtime};

/// Title and artist, with two buttons back to Ciel.
#[component]
pub(super) fn Header(title: String, artist: String) -> Element {
    let Main(main) = use_context();
    let mut mode = use_context::<MiniMode>();
    let to_open = main.clone();
    let to_close = main;
    rsx! {
        header { class: "mini-header",
            div { class: "mini-track",
                div { class: "mini-title", title: "{title}", if title.is_empty() { {tr("Nothing playing")} } else { "{title}" } }
                div { class: "mini-artist", title: "{artist}", if artist.is_empty() { "Ciel" } else { "{artist}" } }
            }
            div { class: "mini-window-actions", onmousedown: keep,
                button { title: tr("Open Ciel"), "aria-label": tr("Open Ciel"),
                    onclick: move |_| {
                        mode.at.set(place(&window()));
                        mode.close(&to_open);
                    },
                    Icon { name: "ArrowUpLeftAndArrowDownRight", size: 13 }
                }
                button { title: tr("Close mini player"), "aria-label": tr("Close mini player"),
                    onclick: move |_| {
                        mode.at.set(place(&window()));
                        mode.close(&to_close);
                    },
                    Icon { name: "Xmark", size: 14 }
                }
            }
        }
    }
}

/// The position bar, with the time played and the time left.
#[component]
pub(super) fn Progress(position: u32, duration: u32) -> Element {
    let runtime = use_runtime();
    // Where the bar is being dragged to, until it is let go.
    let mut dragging = use_signal(|| None::<f64>);
    let length = f64::from(duration);
    let position = dragging().unwrap_or(f64::from(position));
    let progress = if length > 0.0 {
        (position / length * 100.0).min(100.0)
    } else {
        0.0
    };
    let remaining = if length > 0.0 {
        format!("−{}", minutes_seconds((length - position) as u32))
    } else {
        "0:00".to_owned()
    };
    rsx! {
        div { class: "mini-progress", onmousedown: keep,
            input { "aria-label": tr("Playback position"), r#type: "range", min: "0",
                max: "{length.max(1.0)}", step: "0.1", value: "{position}", disabled: length <= 0.0,
                style: "--fill: {progress}%",
                oninput: move |event| dragging.set(event.value().parse().ok()),
                onchange: move |event| {
                    if let Ok(to) = event.value().parse::<f64>() {
                        runtime.player().seek(to.max(0.0));
                    }
                    dragging.set(None);
                },
            }
            div { class: "mini-times",
                span { "{minutes_seconds(position as u32)}" }
                span { "{remaining}" }
            }
        }
    }
}

/// Previous, play or pause, and next.
#[component]
pub(super) fn Transport(playing: bool, none: bool) -> Element {
    let runtime = use_runtime();
    let [back, pausing, on] = [(); 3].map(|()| runtime.clone());
    rsx! {
        div { class: "mini-transport", onmousedown: keep,
            button { "aria-label": tr("Previous track"), title: tr("Previous"), disabled: none,
                onclick: move |_| back.back(),
                Icon { name: "BackwardEndFill", size: 24 }
            }
            button { class: "mini-play", disabled: none,
                "aria-label": if playing { tr("Pause") } else { tr("Play") },
                title: if playing { tr("Pause") } else { tr("Play") },
                onclick: move |_| pausing.player().play_pause(),
                if playing {
                    Icon { name: "PauseFill", size: 28 }
                } else {
                    Icon { name: "PlayFill", size: 28 }
                }
            }
            button { "aria-label": tr("Next track"), title: tr("Next"), disabled: none,
                onclick: move |_| on.next(),
                Icon { name: "ForwardEndFill", size: 24 }
            }
        }
    }
}

/// Mute and the level, then the buttons that open Up Next and the lyrics.
#[component]
pub(super) fn Levels(
    /// Nothing while muted.
    volume: f64,
    /// The panel that is open.
    open: Option<Side>,
    onpanel: EventHandler<Side>,
) -> Element {
    let runtime = use_runtime();
    let speaker = match volume {
        v if v <= 0.0 => "SpeakerSlash",
        v if v < 0.5 => "SpeakerWave1",
        _ => "SpeakerWave2",
    };
    let (up_next, lyrics) = (open == Some(Side::UpNext), open == Some(Side::Lyrics));
    let [muting, setting] = [(); 2].map(|()| runtime.clone());
    rsx! {
        div { class: "mini-volume", onmousedown: keep,
            button { "aria-label": if volume > 0.0 { tr("Mute") } else { tr("Unmute") },
                title: if volume > 0.0 { tr("Mute") } else { tr("Unmute") },
                onclick: move |_| muting.player().mute(),
                Icon { name: speaker, size: 18 }
            }
            input { "aria-label": tr("Volume"), r#type: "range", min: "0", max: "1", step: "0.01",
                value: "{volume}", style: "--fill: {volume * 100.0}%",
                oninput: move |event| {
                    if let Ok(to) = event.value().parse() {
                        setting.player().set_volume(to);
                    }
                },
            }
            button { "aria-label": tr("Queue"), title: tr("Queue"), "aria-pressed": "{up_next}",
                onclick: move |_| onpanel.call(Side::UpNext),
                Icon { name: "ListBullet", size: 18 }
            }
            button { "aria-label": tr("Lyrics"), title: tr("Lyrics"), "aria-pressed": "{lyrics}",
                onclick: move |_| onpanel.call(Side::Lyrics),
                if lyrics {
                    Icon { name: "QuoteBubbleFill", size: 18 }
                } else {
                    Icon { name: "QuoteBubble", size: 18 }
                }
            }
        }
    }
}
