//! The party this device is in: its code, who's listening and what they did.

use std::time::Duration;

use chrono::{Local, TimeZone};
use ciel_core::party::{Connection, Member, State, invite};
use dioxus::prelude::*;

use super::{CARD, CODE};
use crate::i18n::{fill, tr};
use crate::{
    actions::copy_text,
    icons::Icon,
    pages::settings::kit::{
        FOOTER, GROUP, HEADING, INLINE_BUTTON, ROW, ROW_DETAIL, ROW_TEXT, Toggle, VALUE,
    },
    state::use_runtime,
};

const MEMBER_ROW: &str = "relative grid items-center gap-x-3 px-4 py-[11px] type-title-3 hairline-[52px] grid-cols-[24px_minmax(0,1fr)_auto]";

#[component]
pub(super) fn Avatar(member: Member, #[props(default)] large: bool) -> Element {
    let size = if large { "size-9" } else { "size-6" };
    let class = format!(
        "grid place-items-center rounded-full bg-quaternary object-cover type-callout-emphasized {size}"
    );
    let initial: String = member.display_name.chars().take(1).collect();
    rsx! {
        match member.avatar_url {
            Some(address) => rsx! {
                img { class, src: "{address}", alt: "", referrerpolicy: "no-referrer" }
            },
            None => rsx! {
                span { class, {initial.to_uppercase()} }
            },
        }
    }
}

/// `3:07 PM`, local time.
fn clock(at_ms: i64) -> String {
    let time = Local.timestamp_millis_opt(at_ms).single();
    time.map_or_else(String::new, |time| time.format("%-I:%M %p").to_string())
}

#[component]
pub(super) fn InParty(code: String, state: State) -> Element {
    let runtime = use_runtime();
    let mut copied = use_signal(|| 0u32);
    let mut forgotten = use_signal(|| 0u32);
    let host = state.you.as_ref().is_some_and(|you| you.is_host);
    let me = state.you.as_ref().map(|you| you.member_id.clone());
    let locked = state.locked();
    let link = invite(&code, state.server.as_deref());
    let status = match state.connection {
        Connection::Live if state.clock_synced => fill(
            "In sync · {ms} ms round trip",
            &[("ms", &state.round_trip_ms)],
        ),
        Connection::Live => tr("Measuring the clock…").to_owned(),
        Connection::Connecting => tr("Reconnecting…").to_owned(),
        Connection::Offline => tr("Offline").to_owned(),
    };
    let fresh = copied() != forgotten();
    let glyph = if fresh {
        "Checkmark"
    } else {
        "DocumentOnDocument"
    };
    let count = state.members.len();
    let [auto, locking, leaving] = [(); 3].map(|()| runtime.clone());
    rsx! {
        div { class: CARD,
            p { class: CODE, "aria-label": tr("Party code"), "{code}" }
            p { class: FOOTER, "{status}" }
            button {
                r#type: "button",
                class: "inline-flex items-center gap-1.5 rounded-pill bg-quaternary px-3.5 py-1.5 type-callout-emphasized",
                title: "{link}",
                onclick: move |_| {
                    copy_text(&link);
                    let turn = copied() + 1;
                    copied.set(turn);
                    spawn(async move {
                        tokio::time::sleep(Duration::from_millis(1500)).await;
                        forgotten.set(turn);
                    });
                },
                Icon { name: glyph, size: 15 }
                if fresh {
                    {tr("Copied")}
                } else {
                    {tr("Copy Invite Link")}
                }
            }
        }
        h2 { class: HEADING, "Listening · {count} of {state.max_members}" }
        section { class: GROUP,
            for member in state.members.clone() {
                div { key: "{member.member_id}", class: MEMBER_ROW,
                    Avatar { member: member.clone() }
                    span { class: "min-w-0",
                        "{member.display_name}"
                        if me.as_ref() == Some(&member.member_id) {
                            span { class: "text-secondary", " (you)" }
                        }
                    }
                    span { class: VALUE,
                        if member.is_host {
                            span { "aria-label": tr("Host"), Icon { name: "Crown", size: 14 } }
                        }
                        span {
                            class: "size-2 rounded-full",
                            class: if member.connected { "bg-green" } else { "bg-quaternary" },
                            title: if member.connected { tr("Connected") } else { tr("Reconnecting") },
                        }
                        if host && me.as_ref() != Some(&member.member_id) {
                            button {
                                r#type: "button",
                                class: INLINE_BUTTON,
                                title: tr("Remove from the party"),
                                "aria-label": fill("Remove {name} from the party", &[("name", &member.display_name)]),
                                onclick: {
                                    let (runtime, id) = (runtime.clone(), member.member_id.clone());
                                    move |_| runtime.party().kick(&id)
                                },
                                Icon { name: "Person2BadgeMinus", size: 13 }
                            }
                        }
                    }
                }
            }
        }
        h2 { class: HEADING, {tr("Party")} }
        section { class: GROUP,
            Toggle {
                label: "AutoPlay",
                detail: tr("Keep the party going with similar music when the queue runs out."),
                checked: state.playback.autoplay_enabled,
                onchange: move |on| {
                    if !locked {
                        auto.party().set_autoplay(on);
                    }
                },
            }
            if host {
                Toggle {
                    label: tr("Only I control the music"),
                    detail: tr("Others can listen but not play, pause, skip or change the queue."),
                    checked: state.host_only_control,
                    onchange: move |on| locking.party().set_host_only(on),
                }
            }
        }
        if locked {
            p { class: FOOTER,
                {tr("The host controls the music in this party. You can still pause your own device.")}
            }
        }
        if !state.activity.is_empty() {
            h2 { class: HEADING, {tr("Activity")} }
            section { class: GROUP,
                for (at, entry) in state.activity.iter().take(8).enumerate() {
                    div { key: "{at}", class: ROW,
                        span { class: ROW_TEXT,
                            span { "{entry.by} · {entry.action}" }
                            if !entry.detail.is_empty() {
                                span { class: ROW_DETAIL, "{entry.detail}" }
                            }
                        }
                        span { class: ROW_DETAIL, {clock(entry.at_ms)} }
                    }
                }
            }
        }
        button {
            r#type: "button",
            class: "mx-4 mt-6 inline-flex items-center gap-1.5 type-body-emphasized text-red",
            onclick: move |_| leaving.party().leave(),
            Icon { name: "RectanglePortraitAndArrowRight", size: 15 }
            {tr("Leave Party")}
        }
    }
}
