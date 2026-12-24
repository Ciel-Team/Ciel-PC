//! Buttons at the end of the player bar: favourite, more, lyrics, Up Next, devices,
//! the mini player and volume.

use std::{sync::Arc, time::Duration};

use ciel_core::{model::Track, player::Repeat};
use ciel_runtime::{Runtime, own_library, player::local};
use dioxus::prelude::*;

use crate::i18n::{fill, tr};
use crate::{
    icons::Icon,
    keys::VolumeReveal,
    panel::{Panels, Side},
    player::MiniMode,
    state::{Heard, SavedChanged, use_runtime},
    ui::{
        controls::{LevelSlider, PillLoader},
        devices::DevicesButton,
        menu::{rate, use_menu},
        toast::{Toasts, use_toasts},
    },
};

/// These buttons fade out while the volume slider is open.
pub const FADING: &str = "grid h-7 w-6 place-items-center rounded-[6px] text-secondary transition-colors hover:text-primary aria-pressed:text-primary aria-pressed:bg-quinary transition-opacity group-data-volume-open/actions:pointer-events-none group-data-volume-open/actions:opacity-0";
const ACTION: &str = "grid h-7 w-6 place-items-center rounded-[6px] text-secondary transition-colors hover:text-primary aria-pressed:text-primary aria-pressed:bg-quinary";
const FAVORITE: &str = "grid h-7 w-6 place-items-center rounded-[6px] text-secondary transition-colors hover:text-primary aria-pressed:text-primary transition-opacity group-data-volume-open/actions:pointer-events-none group-data-volume-open/actions:opacity-0";
/// How long the volume slider stays after the pointer leaves, so you can reach it.
pub(super) const GRACE: Duration = Duration::from_millis(450);

#[component]
pub(super) fn Actions() -> Element {
    let panels = use_context::<Panels>();
    let track = use_context::<Heard>().now.read().track.clone();
    let runtime = use_runtime();
    let menu = use_menu();
    let mini = use_context::<MiniMode>();
    let mut volume_open = use_signal(|| false);
    let mut leaving = use_signal(|| 0_u32);
    let open = (panels.side)();
    let bubble = match open {
        Some(Side::Lyrics) => "QuoteBubbleFill",
        _ => "QuoteBubble",
    };
    // Likes on YouTube Music when signed in, otherwise in the local library.
    let account = runtime.online().cookies().is_some();
    let starred = track
        .as_ref()
        .is_some_and(|t| !account || local::is_youtube(&t.video_id));
    rsx! {
        div {
            class: "group/actions relative flex items-center justify-end gap-[9px]",
            "data-volume-open": volume_open().then_some("true"),
            onclick: move |event| event.stop_propagation(),
            onmouseenter: move |_| leaving += 1,
            onmouseleave: move |_| {
                leaving += 1;
                let asked = *leaving.peek();
                spawn(async move {
                    tokio::time::sleep(GRACE).await;
                    if *leaving.peek() == asked {
                        volume_open.set(false);
                    }
                });
            },
            if let Some(track) = track {
                if starred {
                    Favorite { key: "{track.video_id}", track: track.clone() }
                }
                button {
                    class: FADING,
                    "aria-label": fill("More options for {title}", &[("title", &track.title)]),
                    "aria-haspopup": "menu",
                    onclick: move |event| menu.show_above(track.clone(), &event),
                    Icon { name: "Ellipsis", size: 18 }
                }
            }
            button {
                class: FADING,
                "aria-label": tr("Lyrics"),
                "aria-pressed": "{open == Some(Side::Lyrics)}",
                onclick: move |_| panels.toggle(Side::Lyrics),
                Icon { name: bubble, size: 18 }
            }
            button {
                class: FADING,
                "aria-label": tr("Up Next"),
                "aria-pressed": "{open == Some(Side::UpNext)}",
                onclick: move |_| panels.toggle(Side::UpNext),
                Icon { name: "ListBullet", size: 18 }
            }
            DevicesButton {}
            button {
                class: FADING,
                "aria-label": "Open mini player",
                title: "Open mini player",
                onclick: move |_| mini.open(),
                Icon { name: "PipEnter", size: 18 }
            }
            Volume { open: volume_open }
        }
    }
}

/// How long the level shows after a volume key.
const REVEAL: Duration = Duration::from_millis(1400);

/// The speaker button mutes; hovering shows the volume slider.
#[component]
pub(super) fn Volume(
    open: Signal<bool>,
    #[props(default = ACTION)] class: &'static str,
    #[props(default = 20)] size: u32,
) -> Element {
    let runtime = use_runtime();
    let now = use_context::<Heard>().now.read().clone();
    let level = if now.muted { 0.0 } else { now.volume };
    let speaker = match level {
        l if l <= 0.0 => "SpeakerSlash",
        l if l < 0.5 => "SpeakerWave1",
        _ => "SpeakerWave2",
    };
    let [wheel, setting, muting] = [(); 3].map(|()| runtime.clone());
    let mut open = open;
    let mut hovered = use_signal(|| false);
    let token = use_context::<VolumeReveal>().0;
    let mut seen = use_hook(|| CopyValue::new(*token.peek()));
    // A volume key shows the slider briefly.
    use_effect(move || {
        let asked = token();
        if seen.replace(asked) == asked {
            return;
        }
        open.set(true);
        spawn(async move {
            tokio::time::sleep(REVEAL).await;
            if *token.peek() == asked && !*hovered.peek() {
                open.set(false);
            }
        });
    });
    rsx! {
        span {
            onmouseenter: move |_| hovered.set(true),
            onmouseleave: move |_| hovered.set(false),
            onwheel: move |event| {
                let down = event.delta().strip_units().y;
                let next = ((level - down.signum() * 0.05).clamp(0.0, 1.0) * 100.0).round() / 100.0;
                if down != 0.0 && next != level {
                    event.prevent_default();
                    open.set(true);
                    wheel.player().set_volume(next);
                }
            },
            div {
                class: "group/volhit absolute top-1/2 right-[var(--volume-gap,33px)] -mt-4 flex h-8 w-24 items-center pointer-events-none translate-x-2 opacity-0 transition-[opacity,translate] data-open:pointer-events-auto data-open:translate-none data-open:opacity-100",
                "data-open": open().then_some("true"),
                LevelSlider {
                    min: 0.0,
                    max: 1.0,
                    step: 0.01,
                    value: level,
                    label: tr("Volume"),
                    class: "w-full",
                    onchange: move |to| setting.player().set_volume(to),
                }
            }
            button {
                class,
                "aria-label": if now.muted { tr("Unmute") } else { tr("Mute") },
                "aria-pressed": "{now.muted}",
                onmouseenter: move |_| open.set(true),
                onfocus: move |_| open.set(true),
                onclick: move |_| muting.player().mute(),
                Icon { name: speaker, size }
            }
        }
    }
}

/// Whether `track` is liked: on YouTube Music when signed in, else in the local library.
/// `None` until that is known.
pub fn use_liked(track: &Track) -> Resource<Option<bool>> {
    let runtime = use_runtime();
    let changed = use_context::<SavedChanged>().0;
    let account = runtime.online().cookies().is_some();
    let id = track.video_id.clone();
    use_resource(move || {
        changed();
        let (online, id) = (runtime.online().clone(), id.clone());
        async move {
            if !account {
                let kept = own_library::read(&online).liked;
                return Some(kept.iter().any(|one| one.video_id == id));
            }
            let asked = tokio::task::spawn_blocking(move || online.youtube()?.like(&id));
            asked.await.ok()?.ok()?
        }
    })
}

/// Likes `track`, or takes the like away.
pub fn toggle_like(
    runtime: Arc<Runtime>,
    track: Track,
    liked: bool,
    toasts: Toasts,
    mut changed: Signal<u32>,
) {
    if runtime.online().cookies().is_some() {
        rate(runtime, track, (!liked).then_some(true), toasts, changed);
    } else {
        own_library::toggle_liked(runtime.online(), track);
        *changed.write() += 1;
    }
}

#[component]
pub(super) fn Favorite(track: Track, #[props(default = FAVORITE)] class: &'static str) -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let changed = use_context::<SavedChanged>().0;
    let fetched = use_liked(&track);
    let liked = fetched() == Some(Some(true));
    let (symbol, label) = match liked {
        true => ("StarFill", tr("Unfavorite")),
        false => ("Star", tr("Favorite")),
    };
    rsx! {
        button {
            class,
            "aria-label": label,
            "aria-pressed": "{liked}",
            disabled: fetched().is_none(),
            onclick: move |_| toggle_like(runtime.clone(), track.clone(), liked, toasts, changed),
            Icon { name: symbol, size: 18 }
        }
    }
}

/// The player bar never shows hours.
pub(super) fn minutes_seconds(seconds: u32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// What the transport buttons say and whether they work.
pub(super) struct Turns {
    pub none: bool,
    pub has_next: bool,
    pub repeat: &'static str,
    pub repeat_symbol: &'static str,
    pub play: &'static str,
}

pub(super) fn turns(heard: &Heard) -> Turns {
    let now = heard.now.read();
    let none = now.track.is_none();
    let (entries, at) = &*heard.queue.read();
    let (repeat, repeat_symbol) = match now.repeat {
        Repeat::Off => (tr("Repeat"), "Repeat"),
        Repeat::All => (tr("Repeat all"), "Repeat"),
        Repeat::One => (tr("Repeat one"), "Repeat1"),
    };
    Turns {
        none,
        has_next: at + 1 < entries.len() || now.repeat != Repeat::Off || (now.autoplay && !none),
        repeat,
        repeat_symbol,
        play: match (now.loading || now.switching, now.playing) {
            (true, _) => tr("Loading"),
            (_, true) => tr("Pause"),
            _ => tr("Play"),
        },
    }
}

/// Play turning into pause and back, or the loader while the song is coming.
#[component]
pub(super) fn PlayGlyph(size: u32, loader: u32) -> Element {
    let now = use_context::<Heard>().now.read().clone();
    if now.loading || now.switching {
        return rsx! { PillLoader { size: loader } };
    }
    let layer = "[grid-area:1/1] transition-[opacity,transform,filter] duration-340 ease-in-out motion-reduce:transition-none";
    let shown = "scale-100 opacity-100 blur-none";
    let hidden = "pointer-events-none scale-50 opacity-0 blur-[4px]";
    let (on_play, on_pause) = match now.playing {
        true => (hidden, shown),
        false => (shown, hidden),
    };
    rsx! {
        span { class: "inline-grid place-items-center", "aria-hidden": "true",
            Icon { name: "PlayFill", size, class: "{layer} {on_play}" }
            Icon { name: "PauseFill", size, class: "{layer} {on_pause}" }
        }
    }
}

/// An invisible slider over the seek bar: drag to preview, release to seek.
#[component]
pub(super) fn SeekInput(mut dragging: Signal<Option<u32>>, at: u32, duration: u32) -> Element {
    let runtime = use_runtime();
    rsx! {
        input {
            r#type: "range",
            class: "absolute inset-0 size-full cursor-pointer opacity-0",
            onkeydown: crate::keys::stay,
            "aria-label": tr("Seek"),
            "aria-valuetext": "{minutes_seconds(at)} of {minutes_seconds(duration)}",
            min: "0",
            max: "{duration}",
            value: "{at}",
            oninput: move |event| dragging.set(event.value().parse().ok()),
            onchange: move |event| {
                if let Ok(to) = event.value().parse() {
                    runtime.player().seek(to);
                }
                dragging.set(None);
            },
        }
    }
}
