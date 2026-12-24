//! Spotify playlists, each matched on YouTube Music.

use std::sync::Arc;

pub(super) mod import;
mod playlist;

use ciel_core::{
    model::{Item, Layout},
    spotify::{self, SignedOut},
};
use dioxus::prelude::*;

pub use playlist::SpotifyPlaylist;

use crate::i18n::tr;
use crate::{
    pages::{
        Header,
        accounts::{Session, use_account},
        browse::GRID,
        library::Row,
    },
    sign_in,
    spotify::{SITE, Spotify},
    state::use_runtime,
    ui::{
        cards::Card,
        states::{BUTTON, Empty, Failed, Loading, STATE},
        toast::use_toasts,
    },
    web_player,
};

/// The Spotify account signed in here, and the ways in and out.
pub fn use_session() -> Session {
    let spotify = use_context::<Spotify>();
    let (asked, forgot) = (spotify.clone(), spotify);
    use_account(
        &SITE,
        sign_in::spotify,
        move || spotify::name(|operation, variables| asked.ask(operation, variables)),
        move || forgot.forget(),
    )
}

#[component]
pub fn SpotifyHome() -> Element {
    let Session {
        name,
        waiting,
        sign_in,
        ..
    } = use_session();
    if name().is_none() {
        return rsx! {
            Header { title: tr("Spotify") }
            div { class: STATE,
                p { class: "type-title-2-emphasized", {tr("Sign in to Spotify")} }
                p { class: "type-body-tall text-secondary",
                    {tr("Ciel uses the Spotify account you sign in to here.")}
                }
                button { class: BUTTON, disabled: waiting(), onclick: move |_| sign_in.call(()), {tr("Sign In")} }
            }
        };
    }
    rsx! {
        Header { title: tr("Spotify") }
        Playlists { name }
    }
}

#[component]
fn Playlists(name: Signal<Option<String>>) -> Element {
    let runtime = use_runtime();
    let spotify = use_context::<Spotify>();
    let toasts = use_toasts();
    let mut name = name;
    let mut importing = use_signal(|| false);
    let source = use_hook(|| {
        let spotify = spotify.clone();
        import::Source {
            name: "Spotify",
            read: Arc::new(move |id: &str| playlist::whole(&spotify, id).map(|page| page.tracks)),
        }
    });
    // Signed out, an import becomes a playlist on this computer.
    let account = runtime.online().cookies().is_some();
    let copied = match account {
        true => tr("Choose from your account and copy them to YouTube Music"),
        false => tr("Choose from your account and copy them to your library"),
    };
    let mut found = use_resource(move || {
        let (spotify, runtime) = (spotify.clone(), runtime.clone());
        async move {
            let asked = tokio::task::spawn_blocking(move || {
                let found =
                    spotify::playlists(|operation, variables| spotify.ask(operation, variables));
                found.map(Arc::new).map_err(|problem| {
                    let ended = problem.is::<SignedOut>();
                    if ended {
                        web_player::keep_name(&runtime, &SITE, None);
                    }
                    (ended, format!("{problem:#}"))
                })
            });
            let answer = asked.await;
            let answer = answer.unwrap_or_else(|problem| Err((false, problem.to_string())));
            if let Err((true, why)) = &answer {
                toasts.say(why.clone());
                name.set(None);
            }
            answer
        }
    });
    match found() {
        None => rsx! { Loading {} },
        Some(Err((_, why))) => rsx! {
            Failed { why, again: move |()| found.restart() }
        },
        Some(Ok(playlists)) if importing() => rsx! {
            import::Importer { playlists, source: source.clone(), onclose: move |()| importing.set(false) }
        },
        Some(Ok(playlists)) => rsx! {
            if playlists.is_empty() {
                Empty { title: tr("No playlists yet"), detail: "" }
            } else {
                div { class: "mx-(--body-gutter) mb-4",
                    div { class: "ciel-library-sections",
                        Row {
                            title: tr("Bring in a Spotify playlist"),
                            detail: copied,
                            icon: "TextBadgePlus",
                            onclick: move |()| importing.set(true),
                        }
                    }
                }
            }
            ul { class: GRID,
                for item in playlists.iter().cloned() {
                    li { key: "{item.id}",
                        Card {
                            // The icon that marks it as Spotify's.
                            item: Item { id: format!("{}{}", spotify::MARK, item.id), ..item },
                            layout: Layout::Square,
                        }
                    }
                }
            }
        },
    }
}
