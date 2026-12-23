//! The song menu's sleep timer and lyrics offset pages.

use ciel_core::{lyrics::Settings, model::Track};
use ciel_runtime::{
    own_library,
    player::{SleepFor, countdown, sleep_length},
};
use dioxus::prelude::*;

use crate::i18n::{fill, tr};
use crate::{
    icons::Icon,
    panel::LyricsChoices,
    state::{Heard, SavedChanged, use_runtime},
    ui::{
        controls::LevelSlider,
        dialog::FIELD,
        menu::account,
        popover::{MenuHeader, MenuItem, MenuSeparator},
        toast::use_toasts,
    },
};

const PRESETS: [u32; 5] = [5, 15, 30, 45, 60];
const SHORTEST: u32 = 5;
const LONGEST: u32 = 240;
const STEP: u32 = 5;
const OFFSET_STEP: f64 = 100.0;

const STEPPER: &str = "grid size-6 flex-none place-items-center rounded-full text-secondary hover:bg-quinary hover:text-primary disabled:opacity-40";
const NUDGE: &str = "grid size-7 flex-none place-items-center rounded-full text-primary/85 transition-colors hover:bg-quaternary disabled:opacity-25";

#[component]
pub fn Back(onback: EventHandler<()>) -> Element {
    rsx! {
        MenuItem { symbol: "ChevronLeft", onselect: move |()| onback.call(()), {tr("Back")} }
        MenuSeparator {}
    }
}

#[component]
pub fn SleepChoices(onback: EventHandler<()>, ondone: EventHandler<()>) -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let heard = use_context::<Heard>();
    let now = heard.now.read();
    let (left, after, fade, custom) = (
        now.sleep_left,
        now.sleep_after_song,
        now.sleep_fade_out,
        now.sleep_minutes,
    );
    drop(now);
    let title = match (left, after) {
        (Some(left), _) => fill("Sleep timer · {time} left", &[("time", &countdown(left))]),
        (None, true) => tr("Sleep timer · after this song").into(),
        (None, false) => tr("Sleep timer").into(),
    };
    let choose = use_callback({
        let runtime = runtime.clone();
        move |minutes: u32| {
            runtime.player().set_sleep(SleepFor::Minutes(minutes));
            toasts.say(fill(
                "Sleep timer set for {time}",
                &[("time", &sleep_length(minutes))],
            ));
            ondone.call(());
        }
    });
    let [song, shorter, longer, faded, off] = [(); 5].map(|()| runtime.clone());
    rsx! {
        Back { onback }
        MenuHeader { "{title}" }
        MenuItem {
            checked: after,
            onselect: move |()| {
                song.player().set_sleep(SleepFor::AfterSong);
                toasts.say(tr("Playback will stop after this song"));
                ondone.call(());
            },
            {tr("After this song")}
        }
        for minutes in PRESETS {
            MenuItem { key: "{minutes}", checked: false, onselect: move |()| choose.call(minutes), "{sleep_length(minutes)}" }
        }
        div { class: "flex items-center gap-2 rounded-[9px] px-2 py-1",
            span { class: "inline-grid w-3.5 flex-none" }
            button {
                class: "min-w-0 flex-1 truncate rounded-[7px] py-0.5 text-start type-body text-primary hover:bg-quinary",
                onclick: move |_| choose.call(custom),
                "Custom · {sleep_length(custom)}"
            }
            button {
                class: STEPPER,
                "aria-label": tr("Shorter"),
                disabled: custom <= SHORTEST,
                onclick: move |_| shorter.player().set_sleep_minutes(custom.saturating_sub(STEP)),
                Icon { name: "Minus", size: 13 }
            }
            button {
                class: STEPPER,
                "aria-label": tr("Longer"),
                disabled: custom >= LONGEST,
                onclick: move |_| longer.player().set_sleep_minutes(custom + STEP),
                Icon { name: "Plus", size: 13 }
            }
        }
        MenuSeparator {}
        MenuItem {
            checked: fade,
            description: tr("Lowers the volume over the last 30 seconds"),
            onselect: move |()| faded.player().set_sleep_fade_out(!fade),
            {tr("Fade out")}
        }
        if left.is_some() || after {
            MenuItem {
                destructive: true,
                onselect: move |()| {
                    off.player().set_sleep(SleepFor::Off);
                    toasts.say(tr("Sleep timer off"));
                    ondone.call(());
                },
                {tr("Turn off timer")}
            }
        }
    }
}

/// "+0.3 s", "-1.2 s", "0.0 s".
pub fn offset_label(ms: f64) -> String {
    let sign = if ms > 0.0 { "+" } else { "" };
    format!("{sign}{:.1} s", ms / 1000.0)
}

#[component]
pub fn OffsetChoices(onback: EventHandler<()>) -> Element {
    let runtime = use_runtime();
    let LyricsChoices(mut choices) = use_context();
    let offset = choices.read().offset_ms;
    let set = use_callback(move |to: f64| {
        let mut settings = choices.peek().clone();
        settings.offset_ms = to.clamp(-Settings::MOST_OFFSET, Settings::MOST_OFFSET);
        runtime
            .online()
            .keep(Settings::KEY, serde_json::json!(settings));
        choices.set(settings);
    });
    let reset = if offset == 0.0 {
        "cursor-default text-primary/35"
    } else {
        "cursor-pointer text-primary/85 hover:bg-quinary"
    };
    rsx! {
        Back { onback }
        div { class: "px-2.5 pt-1 pb-2",
            div { class: "type-[700_15px/19px] text-primary", {tr("Lyrics offset")} }
            p { class: "mt-0.5 type-caption-1 text-secondary", {tr("Positive values show lyrics later")} }
            div { class: "mt-3 rounded-[14px] bg-quinary px-2.5 py-3 text-center",
                div { class: "type-[600_21px/26px] tabular-nums text-primary", "{offset_label(offset)}" }
                div { class: "mt-2.5 flex items-center gap-1.5",
                    button {
                        r#type: "button",
                        class: NUDGE,
                        "aria-label": tr("Decrease lyrics offset"),
                        disabled: offset <= -Settings::MOST_OFFSET,
                        onclick: move |_| set.call(offset - OFFSET_STEP),
                        Icon { name: "Minus", size: 14 }
                    }
                    LevelSlider {
                        min: -Settings::MOST_OFFSET,
                        max: Settings::MOST_OFFSET,
                        step: OFFSET_STEP,
                        value: offset,
                        label: tr("Lyrics offset"),
                        class: "flex-1",
                        onchange: move |to| set.call(to),
                    }
                    button {
                        r#type: "button",
                        class: NUDGE,
                        "aria-label": tr("Increase lyrics offset"),
                        disabled: offset >= Settings::MOST_OFFSET,
                        onclick: move |_| set.call(offset + OFFSET_STEP),
                        Icon { name: "Plus", size: 14 }
                    }
                }
            }
            div { class: "mt-2.5 flex justify-center",
                button {
                    r#type: "button",
                    disabled: offset == 0.0,
                    class: "rounded-pill px-4 py-1.5 type-caption-1 font-medium transition-colors {reset}",
                    onclick: move |_| set.call(0.0),
                    {tr("Reset")}
                }
            }
        }
    }
}

/// The split heart on "Dislike".
#[component]
pub fn BrokenHeart() -> Element {
    rsx! {
        svg {
            width: "18",
            height: "18",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "1.85",
            "stroke-linecap": "round",
            "stroke-linejoin": "round",
            "aria-hidden": "true",
            path { d: "M10.8 19.6 4.4 13.5a4.6 4.6 0 0 1 6.4-6.6l.9.9-1.1 3.2 2.1 2.2-1.4 3.5z" }
            path { d: "m13.2 19.6 6.4-6.1a4.6 4.6 0 0 0-6.4-6.6l-.3.3 1.2 3.3-2.1 2.2 1.5 3.6z" }
        }
    }
}

/// The playlists these songs can go in: the account's, or signed out, this computer's.
#[component]
pub fn Playlists(tracks: Vec<Track>, ondone: EventHandler<()>) -> Element {
    match use_runtime().online().cookies().is_some() {
        true => {
            let ids: Vec<String> = tracks.into_iter().map(|t| t.video_id).collect();
            rsx! { Theirs { ids, ondone } }
        }
        false => rsx! { Mine { tracks, ondone } },
    }
}

#[component]
fn Mine(tracks: Vec<Track>, ondone: EventHandler<()>) -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let mut changed = use_context::<SavedChanged>().0;
    let mut name = use_signal(String::new);
    let lists = own_library::read(runtime.online()).playlists;
    let (making, songs) = (runtime.clone(), tracks.clone());
    rsx! {
        for list in lists {
            MenuItem {
                key: "{list.id}",
                onselect: {
                    let (runtime, tracks) = (runtime.clone(), tracks.clone());
                    let (page, title) = (list.page_id(), list.title.clone());
                    move |()| {
                        own_library::add_to(runtime.online(), &page, tracks.clone());
                        toasts.say(format!("Added to {title}"));
                        *changed.write() += 1;
                        ondone.call(());
                    }
                },
                "{list.title}"
            }
        }
        input {
            class: FIELD,
            "aria-label": "New playlist name",
            placeholder: "New playlist, then Enter",
            value: "{name}",
            oninput: move |event| name.set(event.value()),
            onkeydown: move |event| {
                let title = name().trim().to_owned();
                if event.key() == Key::Named(NamedKey::Enter) && !title.is_empty() {
                    own_library::new_playlist(making.online(), &title, songs.clone());
                    toasts.say(format!("Added to {title}"));
                    *changed.write() += 1;
                    ondone.call(());
                }
                crate::keys::stay(event);
            },
        }
    }
}

#[component]
fn Theirs(ids: Vec<String>, ondone: EventHandler<()>) -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let found = use_resource({
        let (runtime, id) = (runtime.clone(), ids.first().cloned().unwrap_or_default());
        move || {
            let (online, id) = (runtime.online().clone(), id.clone());
            async move {
                let asked =
                    tokio::task::spawn_blocking(move || online.youtube()?.own_playlists(&id));
                asked.await.ok()?.ok()
            }
        }
    });
    let note = "px-2.5 py-2 type-body text-secondary";
    rsx! {
        match found() {
            None => rsx! { p { class: note, {tr("Loading…")} } },
            Some(None) => rsx! { p { class: note, {tr("Couldn’t get your playlists.")} } },
            Some(Some(list)) => rsx! {
                for playlist in list {
                    MenuItem {
                        key: "{playlist.name}",
                        onselect: {
                            let (runtime, ids, playlist) = (runtime.clone(), ids.clone(), playlist.clone());
                            move |()| {
                                account::add_to(runtime.clone(), ids.clone(), playlist.clone(), toasts);
                                ondone.call(());
                            }
                        },
                        "{playlist.name}"
                    }
                }
            },
        }
    }
}
