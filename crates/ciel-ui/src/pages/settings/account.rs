//! Settings › Account & Integrations.

use ciel_runtime::discord::Profile;
use dioxus::prelude::*;
use serde_json::json;

use super::{
    Which,
    brand::{Brand, Glyph},
    kit::{Frame, GROUP, INLINE_BUTTON, INTEGRATION, LinkRow, Stored, Toggle, VALUE},
    scrobbling::Scrobbling,
};
use crate::i18n::{fill, tr};
use crate::{
    account::{Epoch, who},
    nav::{Route, use_nav},
    pages::spotify::use_session,
    spotify::canvas_wanted,
    state::use_runtime,
};

#[component]
pub fn Account() -> Element {
    let runtime = use_runtime();
    let nav = use_nav();
    let Epoch(epoch) = use_context();
    let spotify = use_session();
    let found = use_resource({
        let runtime = runtime.clone();
        move || {
            let _ = epoch();
            who(runtime.clone())
        }
    });
    let who = found.read().clone();
    let youtube = match &who {
        None => tr("Checking…").to_owned(),
        Some(who) if !who.signed_in => tr("Not signed in").to_owned(),
        Some(who) => who
            .chosen_name()
            .unwrap_or_else(|| tr("Signed in").to_owned()),
    };
    let signed_in = who.is_some_and(|who| who.signed_in);
    let (spotify_text, spotify_action) = match (spotify.name)() {
        Some(name) => (
            fill("Signed in as {name}", &[("name", &name)]),
            "Disconnect",
        ),
        None if (spotify.waiting)() => (tr("Signing in…").to_owned(), "Sign In"),
        None => (tr("Not signed in").to_owned(), "Sign In"),
    };
    let discord = if Profile::read(runtime.online()).0 {
        tr("On")
    } else {
        tr("Off")
    };
    rsx! {
        Frame { title: tr("Account & Integrations"),
            section { class: GROUP,
                div { class: INTEGRATION,
                    Glyph { brand: Brand::YouTubeMusic }
                    span { class: "min-w-0", {tr("YouTube Music")} }
                    span { class: VALUE, "{youtube}" }
                }
                div { class: INTEGRATION,
                    Glyph { brand: Brand::Spotify }
                    span { class: "min-w-0", {tr("Spotify")} }
                    span { class: VALUE,
                        span { "{spotify_text}" }
                        button {
                            class: INLINE_BUTTON,
                            disabled: (spotify.waiting)(),
                            onclick: move |_| match spotify_action {
                                "Disconnect" => spotify.sign_out.call(()),
                                _ => spotify.sign_in.call(()),
                            },
                            {tr(spotify_action)}
                        }
                    }
                }
                LinkRow {
                    lead: rsx! { Glyph { brand: Brand::Discord } },
                    title: tr("Discord"),
                    value: discord,
                    onclick: move |()| nav.go(Route::Setting(Which::Discord)),
                }
            }
            section { class: "{GROUP} mt-3 empty:hidden",
                Stored {
                    name: "shareHistory",
                    label: tr("Share Listening Activity to YouTube"),
                    detail: tr("Songs you play here go to your YouTube Music history and shape its recommendations."),
                    icon: "ClockArrowTriangleheadCounterclockwiseRotate90",
                    otherwise: true,
                }
                if signed_in {
                    Stored {
                        name: "premiumAudio",
                        label: tr("YouTube Premium Audio"),
                        detail: tr("I have Premium: stream ~256 kbps instead of 160, from the next song."),
                        icon: "Sparkles",
                    }
                }
                if (spotify.name)().is_some() {
                    Canvas {}
                }
            }
            Scrobbling {}
        }
    }
}

/// Spotify Canvas, offered once signed in to Spotify.
#[component]
fn Canvas() -> Element {
    let runtime = use_runtime();
    let mut on = use_signal(|| canvas_wanted(&runtime));
    rsx! {
        Toggle {
            label: tr("Spotify Canvas"),
            detail: tr("Spotify’s looping clip behind lyrics. Off on metered data or reduced motion."),
            icon: "Movieclapper",
            checked: on(),
            onchange: move |to| {
                runtime.online().keep("spotify", json!({ "canvas": to }));
                on.set(to);
            },
        }
    }
}
