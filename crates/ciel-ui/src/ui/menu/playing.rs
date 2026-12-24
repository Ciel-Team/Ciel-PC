//! Extra items in the player's menu: mini player, other version, settings, log and AI
//! report.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use ciel_core::{ai_music, choices, model::Track, youtube::Version as OtherCut};
use ciel_runtime::player::tracklog;
use dioxus::{core::spawn_forever, desktop::tao::window::Fullscreen, prelude::*};

use super::Page;
use crate::i18n::{fill, tr};
use crate::{
    icons::Icon,
    panel::Panels,
    player::{MiniMode, MixOpen},
    state::{Heard, use_runtime},
    ui::{
        popover::{MenuItem, MenuSeparator},
        toast::use_toasts,
    },
};

/// Whether the song is a video, and its other version if it has one.
type Found = (bool, Option<OtherCut>);

/// A song with no album is treated as a video until YouTube says otherwise.
fn video_of(track: &Track, found: Option<&Found>) -> bool {
    found.map_or(track.album.is_none(), |(video, _)| *video)
}

/// Set while the window is full screen because of the menu.
static FILLED: AtomicBool = AtomicBool::new(false);

/// Leaves a full screen the menu entered, and no other.
pub fn leave_full_screen() {
    if FILLED.swap(false, Relaxed) {
        dioxus::desktop::window().window.set_fullscreen(None);
    }
}

/// The full player's row that fills the screen and gives it back.
#[component]
fn FillScreen(onclose: EventHandler<()>) -> Element {
    let window = dioxus::desktop::window();
    let filling = window.window.fullscreen().is_some();
    let (label, symbol) = match filling {
        true => (tr("Exit full screen"), "ArrowDownRightAndArrowUpLeft"),
        false => (tr("Enter full screen"), "ArrowUpLeftAndArrowDownRight"),
    };
    rsx! {
        MenuItem {
            symbol,
            onselect: move |()| {
                onclose.call(());
                FILLED.store(!filling, Relaxed);
                window.window.set_fullscreen((!filling).then_some(Fullscreen::Borderless(None)));
            },
            "{label}"
        }
    }
}

/// The rows under the quick actions.
#[component]
pub fn Top(track: Track, onclose: EventHandler<()>) -> Element {
    let mini = use_context::<MiniMode>();
    let panels = use_context::<Panels>();
    let runtime = use_runtime();
    let youtube = ciel_runtime::player::local::is_youtube(&track.video_id);
    // In a party everyone hears the same cut.
    let version = youtube && !choices::on(&choices::IN_PARTY);
    let online = runtime.online();
    let on_addon =
        youtube && online.taken(&track.video_id).is_some() && !online.is_original(&track.video_id);
    let addons_on = youtube
        && online.addon_choices().play_from_addons
        && online.addons().iter().any(|addon| addon.enabled);
    let copy = addons_on || on_addon;
    let found = use_resource({
        let (runtime, track) = (runtime.clone(), track.clone());
        move || {
            let (online, track) = (runtime.online().clone(), track.clone());
            async move {
                if !version {
                    return None;
                }
                let asked = tokio::task::spawn_blocking(move || online.youtube()?.versions(&track));
                asked.await.ok()?.ok()
            }
        }
    });
    let found = found.read().clone().flatten();
    let video = video_of(&track, found.as_ref());
    rsx! {
        MenuItem {
            symbol: "PipEnter",
            onselect: move |()| {
                onclose.call(());
                mini.open();
            },
            {tr("Open mini player")}
        }
        if *panels.full.peek() {
            FillScreen { onclose }
        }
        if version || copy {
            MenuSeparator {}
        }
        if copy {
            Copy { track: track.clone(), on_addon, video, onclose }
        }
        if version {
            Version { track, found, onclose }
        }
    }
}

/// "Revert to Original" over an add-on's copy, "Upgrade Quality" over YouTube's.
#[component]
fn Copy(track: Track, on_addon: bool, video: bool, onclose: EventHandler<()>) -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let heard = use_context::<Heard>();
    let stream = heard.now.read().stream.clone();
    if on_addon {
        // The stream's words end with where it is from.
        let from = stream.rsplit(" · ").next().filter(|from| !from.is_empty());
        let from = from.map_or_else(String::new, |from| {
            fill("Playing from {from}", &[("from", &from)])
        });
        return rsx! {
            MenuItem {
                symbol: "Sparkles",
                description: from,
                onselect: move |()| {
                    onclose.call(());
                    runtime.player().revert(runtime.online(), &track.video_id);
                    toasts.say(tr("Back to YouTube’s original"));
                },
                {tr("Revert to Original")}
            }
        };
    }
    let why = match (video, stream.is_empty()) {
        (true, _) => tr("Music videos play from YouTube"),
        (false, true) => tr("Waiting for the stream…"),
        (false, false) => "",
    };
    let upgrading = runtime.online().upgrading(&track.video_id);
    let nothing = runtime.online().nothing_better(&track.video_id);
    let label = match () {
        () if upgrading => tr("Upgrading Quality…"),
        () if nothing => tr("No Better Copy Found"),
        () => tr("Upgrade Quality"),
    };
    rsx! {
        MenuItem {
            symbol: "Sparkles",
            description: why,
            disabled: upgrading || nothing || !why.is_empty(),
            onselect: move |()| {
                onclose.call(());
                toasts.say(tr("Looking for a better copy…"));
                let (runtime, track, stream) = (runtime.clone(), track.clone(), stream.clone());
                let seconds = f64::from(heard.now.peek().duration);
                spawn_forever(async move {
                    let upgraded = tokio::task::spawn_blocking(move || {
                        let player = runtime.player();
                        player.upgrade(runtime.online(), &track, Some(&stream), seconds)
                    });
                    toasts.say(match upgraded.await {
                        Ok(true) => tr("Upgraded to the addon’s copy"),
                        _ => tr("No better copy found"),
                    });
                });
            },
            "{label}"
        }
    }
}

/// Convert to Video or Convert to Audio.
#[component]
fn Version(track: Track, found: Option<Found>, onclose: EventHandler<()>) -> Element {
    let runtime = use_runtime();
    let video = video_of(&track, found.as_ref());
    let other = found.as_ref().and_then(|(_, other)| other.clone());
    let label = match (found.is_some() && other.is_none(), video) {
        (true, true) => tr("No Audio Version"),
        (true, false) => tr("No Video Version"),
        (false, true) => tr("Convert to Audio"),
        (false, false) => tr("Convert to Video"),
    };
    let symbol = if video { "MusicNote" } else { "Video" };
    rsx! {
        MenuItem {
            symbol,
            disabled: other.is_none(),
            onselect: move |()| {
                if let Some(version) = other.clone() {
                    onclose.call(());
                    runtime.player().swap(track.video_id.clone(), version);
                }
            },
            "{label}"
        }
    }
}

/// Lyrics offset, Sleep timer, Automix overview and Copy log.
#[component]
pub(super) fn Settings(
    track: Track,
    /// The lyrics' offset in words, if they have one.
    offset: String,
    onpage: EventHandler<Page>,
    onclose: EventHandler<()>,
) -> Element {
    let toasts = use_toasts();
    let heard = use_context::<Heard>();
    let MixOpen(mut mix) = use_context();
    let timer = match (
        heard.now.read().sleep_left,
        heard.now.read().sleep_after_song,
    ) {
        (Some(_), _) => tr("On"),
        (None, true) => tr("After this song"),
        (None, false) => "",
    };
    let automix = heard.now.read().automix;
    let chevron = || rsx! { Icon { name: "ChevronRight", size: 14 } };
    rsx! {
        MenuSeparator {}
        MenuItem {
            symbol: "SliderHorizontal3",
            description: offset,
            trailing: chevron(),
            onselect: move |()| onpage.call(Page::Offset),
            {tr("Lyrics offset")}
        }
        MenuItem {
            symbol: "MoonZzz",
            description: timer,
            trailing: chevron(),
            onselect: move |()| onpage.call(Page::Sleep),
            {tr("Sleep timer")}
        }
        if automix {
            MenuItem {
                symbol: "Waveform",
                onselect: move |()| {
                    onclose.call(());
                    mix.set(true);
                },
                {tr("Automix overview")}
            }
        }
        MenuItem {
            symbol: "Ladybug",
            onselect: move |()| {
                onclose.call(());
                let (lines, text) = log(&track, &heard);
                crate::actions::copy_text(&text);
                let said = if lines == 1 { "Copied 1 log line" } else { "Copied {lines} log lines" };
                toasts.say(fill(said, &[("lines", &lines)]));
            },
            {tr("Copy log")}
        }
    }
}

/// The song's log lines and playback details, for "Copy log".
fn log(track: &Track, heard: &Heard) -> (usize, String) {
    let lines = tracklog::of(&track.video_id);
    let (count, id) = (lines.len(), &track.video_id);
    let mut text = vec![format!("{} — {} ({id})", track.title, track.artist_line())];
    text.extend(lines);
    let now = heard.now.read();
    if now.track.as_ref().is_some_and(|one| one.video_id == *id) && !now.stream.is_empty() {
        text.push(String::new());
        text.push("— Stats for nerds —".to_owned());
        text.push(format!("Stream: {}", now.stream));
    }
    (count, text.join("\n"))
}

/// Report as AI, and taking it back.
#[component]
pub fn Report(track: Track, onclose: EventHandler<()>) -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let reported = ai_music::reported(&track.video_id);
    rsx! {
        MenuItem {
            symbol: "Sparkles",
            destructive: !reported,
            onselect: move |()| {
                onclose.call(());
                let toggle = {
                    let (runtime, track) = (runtime.clone(), track.clone());
                    move || {
                        let kept = ai_music::toggle_report(&track.video_id, &track.artists);
                        runtime.online().keep(ai_music::KEY, kept);
                    }
                };
                toggle();
                // Stop AutoPlay from playing what was just hidden.
                if !reported && runtime.playing_suggested(&track.video_id) {
                    runtime.next();
                }
                let said = match reported {
                    true => tr("AI report removed"),
                    false => tr("Artist hidden from recommendations"),
                };
                toasts.offer(said, tr("Undo"), toggle);
            },
            if reported { {tr("Not AI after all")} } else { {tr("Report as AI")} }
        }
    }
}
