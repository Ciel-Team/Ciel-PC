//! What is known about a song: release, play counts, credits and, while it plays, the
//! stream.

use std::time::Duration;

use ciel_core::{addons, clock, model::Track, youtube::Info};
use dioxus::prelude::*;

use crate::i18n::{fill, tr};
use crate::{
    actions::copy_text,
    icons::Icon,
    state::{Heard, use_runtime},
    ui::toast::use_toasts,
};

/// The song whose dialog is open.
#[derive(Clone, Copy)]
pub struct SongInfo(pub Signal<Option<Track>>);

const ROW: &str = "flex items-baseline justify-between gap-4 border-t border-white/10 py-2.5";
const NAME: &str = "w-[116px] shrink-0 text-[13px] leading-[18px] text-white/60";
const VALUE: &str = "min-w-0 flex-1 text-right text-[13px] leading-[18px] break-words";
const FOOT: &str = "w-full rounded-[18px] text-[15px] hover:bg-white/10";

#[component]
pub fn SongInfoDialog() -> Element {
    let SongInfo(mut shown) = use_context();
    let Some(track) = shown() else {
        return rsx! {};
    };
    rsx! {
        div { class: "fixed inset-0 z-(--z-modal) grid size-full place-items-center overflow-hidden p-4",
            "data-modal": "true",
            onkeydown: move |event: KeyboardEvent| {
                event.stop_propagation();
                if event.key() == Key::Named(NamedKey::Escape) {
                    shown.set(None);
                }
            },
            // The dim and blur sit beside the card, so the card has something to blur.
            div { "aria-hidden": "true", class: "absolute inset-0 animate-fade bg-black/32 backdrop-blur-[10px] backdrop-saturate-[120%]",
                onpointerdown: move |_| shown.set(None),
            }
            Card { key: "{track.video_id}", track }
        }
    }
}

#[component]
fn Card(track: Track) -> Element {
    let SongInfo(mut shown) = use_context();
    let runtime = use_runtime();
    let toasts = use_toasts();
    let id = track.video_id.clone();
    // Only YouTube songs have a page to query.
    let asks = id.len() == 11
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-".contains(c));
    let mut attempt = use_signal(|| 0_u32);
    let mut found = use_signal(|| None::<Info>);
    use_future({
        let (online, track) = (runtime.online().clone(), track.clone());
        move || {
            let tried = attempt();
            let (online, track) = (online.clone(), track.clone());
            async move {
                if !asks {
                    return;
                }
                if tried > 0 {
                    found.set(None);
                }
                let asked = tokio::task::spawn_blocking(move || match online.youtube() {
                    Ok(youtube) => youtube.info(&track),
                    Err(_) => Info {
                        partial: true,
                        ..Info::default()
                    },
                });
                if let Ok(info) = asked.await {
                    found.set(Some(info));
                }
            }
        }
    });
    let info = found();
    let loading = asks && info.is_none();
    let info = info.unwrap_or_default();

    let now = use_context::<Heard>().now.read().clone();
    let playing = now.track.as_ref().is_some_and(|t| t.video_id == id);
    let artists = track.artist_line();
    let own_album = track.album.as_ref().map(|album| album.name.clone());
    let standard = [
        ("Album", info.album.clone().or(own_album)),
        ("Release date", info.released.clone()),
        ("Views", info.views.clone()),
        ("Likes", info.likes.clone()),
        ("Comments", info.comments.clone()),
    ];
    let seconds = track
        .duration_sec
        .or(playing.then(|| f64::from(now.duration)))
        .filter(|seconds| *seconds > 0.0);
    let source = if addons::parts(&id).is_some() {
        tr("Source ID")
    } else {
        tr("Video ID")
    };
    let extra = [
        ("Duration", seconds.map(clock), false),
        (
            "Explicit",
            track.explicit.then(|| tr("Yes").to_owned()),
            false,
        ),
        ("Plays", track.plays.clone(), false),
        (source, Some(id), true),
        (
            "Stream",
            (playing && !now.stream.is_empty()).then(|| now.stream.clone()),
            false,
        ),
    ];
    rsx! {
        div { role: "dialog", "aria-modal": "true", "aria-labelledby": "song-info-title",
            class: "relative flex w-[min(390px,calc(100vw-32px))] animate-zoom flex-col overflow-hidden rounded-[26px] border border-white/22 bg-[rgba(24,24,28,0.58)] bg-[linear-gradient(180deg,rgba(255,255,255,0.10)_0%,rgba(255,255,255,0.02)_38%,rgba(0,0,0,0.06)_100%)] text-white shadow-[inset_0_0.5px_0_rgba(255,255,255,0.35),0_24px_64px_rgba(0,0,0,0.52)] [backdrop-filter:blur(28px)_saturate(180%)]",
            tabindex: "-1",
            // Inline, to override the stylesheet's focus ring; the web app shows none
            // here.
            style: "outline: none",
            // Takes keyboard focus (for Escape) once visible.
            onmounted: move |event| async move {
                tokio::time::sleep(Duration::from_millis(50)).await;
                let _ = event.set_focus(true).await;
            },
            div { class: "px-5 pt-4 pb-3.5 text-center",
                h2 { id: "song-info-title", class: "text-[17px] leading-[22px] font-bold tracking-[-0.01em]", {tr("Song Info")} }
                p { class: "mt-1 line-clamp-2 text-[13px] leading-[17px] font-medium text-white/95", "{track.title}" }
                if !artists.is_empty() {
                    p { class: "truncate text-[13px] leading-[17px] text-white/60", "{artists}" }
                }
            }
            dl { class: "max-h-[min(460px,calc(100vh-200px))] overflow-y-auto border-t border-white/12 px-5 pb-2 [scrollbar-width:none]",
                for (label, value) in standard {
                    div { key: "{label}", class: "{ROW} first:border-t-0",
                        dt { class: NAME, {tr(label)} }
                        dd { class: VALUE,
                            if let Some(value) = value {
                                span { class: "text-white", "{value}" }
                            } else if loading {
                                span { class: "ml-auto inline-block animate-spin align-[-2px] text-white/50", "aria-label": fill("Loading {label}", &[("label", &tr(label))]),
                                    Icon { name: "CircleDotted", size: 14 }
                                }
                            } else {
                                span { class: "text-white/45", {tr("Unavailable")} }
                            }
                        }
                    }
                }
                for (label, value, copyable) in extra {
                    if let Some(value) = value {
                        div { key: "{label}", class: ROW,
                            dt { class: NAME, {tr(label)} }
                            dd { class: "{VALUE} text-white",
                                if copyable {
                                    span { class: "inline-flex max-w-full items-center justify-end gap-1.5",
                                        button { class: "shrink-0 rounded-full p-1 text-white/55 transition-colors hover:bg-white/12 hover:text-white",
                                            "aria-label": fill("Copy {label}", &[("label", &label)]),
                                            onclick: {
                                                move |_| {
                                                    copy_text(&value);
                                                    toasts.say(fill("{label} copied", &[("label", &label)]));
                                                }
                                            },
                                            Icon { name: "DocumentOnDocument", size: 13 }
                                        }
                                        span { class: "min-w-0 break-all", "{value}" }
                                    }
                                } else {
                                    "{value}"
                                }
                            }
                        }
                    }
                }
                for (role, names) in info.credits.clone() {
                    div { key: "{role}-{names}", class: ROW,
                        dt { class: NAME, "{role}" }
                        dd { class: "{VALUE} text-white", "{names}" }
                    }
                }
                if info.partial {
                    p { class: "pt-1 pb-2 text-[12px] leading-[16px] text-red", {tr("Couldn’t load full song info.")} }
                }
            }
            if info.partial {
                div { class: "border-t border-white/12 p-2 pb-0",
                    button { class: "{FOOT} py-2 font-medium text-white/90", onclick: move |_| attempt += 1, {tr("Retry")} }
                }
            }
            div { class: "border-t border-white/12 p-2",
                button { class: "{FOOT} py-2.5 font-semibold text-white",
                    onclick: move |_| shown.set(None),
                    {tr("Done")}
                }
            }
        }
    }
}
