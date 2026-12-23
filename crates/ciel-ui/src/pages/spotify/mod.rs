//! Spotify playlists, each matched on YouTube Music.

use std::sync::Arc;

mod import;
mod playlist;

use ciel_core::{
    model::{Item, Layout},
    spotify::{self, SignedOut},
};
use ciel_runtime::Runtime;
use dioxus::prelude::*;

pub use playlist::SpotifyPlaylist;

use crate::i18n::tr;
use crate::{
    pages::{Header, browse::GRID, library::Row},
    sign_in,
    spotify::{NAME, Spotify, folder},
    state::use_runtime,
    ui::{
        cards::Card,
        states::{BUTTON, Empty, Failed, Loading, STATE},
        toast::use_toasts,
    },
};

fn kept_name(runtime: &Runtime) -> Option<String> {
    let store = runtime.online().store();
    store.extension.get(NAME)?.as_str().map(str::to_owned)
}

fn keep_name(runtime: &Runtime, name: Option<&str>) {
    let mut store = runtime.online().store();
    match name {
        Some(name) => store.extension.set(NAME, name.into()),
        None => store.extension.remove(NAME),
    }
    if let Err(problem) = store.extension.save() {
        eprintln!("spotify: {problem:#}");
    }
}

/// The Spotify account signed in here, and the ways in and out.
#[derive(Clone, Copy)]
pub struct Session {
    pub name: Signal<Option<String>>,
    pub waiting: Signal<bool>,
    pub sign_in: Callback<()>,
    pub sign_out: Callback<()>,
}

pub fn use_session() -> Session {
    let runtime = use_runtime();
    let spotify = use_context::<Spotify>();
    let toasts = use_toasts();
    let mut name = use_signal({
        let runtime = runtime.clone();
        move || kept_name(&runtime)
    });
    let mut waiting = use_signal(|| false);
    let sign_in = use_callback({
        let (runtime, spotify) = (runtime.clone(), spotify.clone());
        move |()| {
            if *waiting.peek() {
                return;
            }
            waiting.set(true);
            let (runtime, spotify) = (runtime.clone(), spotify.clone());
            spawn(async move {
                let done = tokio::task::spawn_blocking(move || {
                    if !sign_in::spotify(&folder(runtime.online().profile()))? {
                        return anyhow::Ok(None);
                    }
                    let name =
                        spotify::name(|operation, variables| spotify.ask(operation, variables))?;
                    keep_name(&runtime, Some(&name));
                    Ok(Some(name))
                })
                .await;
                waiting.set(false);
                match done {
                    Ok(Ok(Some(found))) => name.set(Some(found)),
                    Ok(Ok(None)) => {}
                    Ok(Err(problem)) => toasts.say(format!("{problem:#}")),
                    Err(problem) => eprintln!("spotify: {problem}"),
                }
            });
        }
    });
    let sign_out = use_callback(move |()| {
        spotify.forget();
        keep_name(&runtime, None);
        name.set(None);
    });
    Session {
        name,
        waiting,
        sign_in,
        sign_out,
    }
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
    // Imports are saved to the YouTube Music account, so there has to be one.
    let can_import = runtime.online().cookies().is_some();
    let mut found = use_resource(move || {
        let (spotify, runtime) = (spotify.clone(), runtime.clone());
        async move {
            let asked = tokio::task::spawn_blocking(move || {
                let found =
                    spotify::playlists(|operation, variables| spotify.ask(operation, variables));
                found.map(Arc::new).map_err(|problem| {
                    let ended = problem.is::<SignedOut>();
                    if ended {
                        keep_name(&runtime, None);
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
            import::Importer { playlists, onclose: move |()| importing.set(false) }
        },
        Some(Ok(playlists)) => rsx! {
            if playlists.is_empty() {
                Empty { title: tr("No playlists yet"), detail: "" }
            } else {
                div { class: "mx-(--body-gutter) mb-4",
                    if can_import {
                        div { class: "ciel-library-sections",
                            Row {
                                title: tr("Bring in a Spotify playlist"),
                                detail: tr("Choose from your account and copy them to YouTube Music"),
                                icon: "TextBadgePlus",
                                onclick: move |()| importing.set(true),
                            }
                        }
                    } else {
                        p { class: "type-callout text-secondary",
                            {tr("Sign in to YouTube Music to import these.")}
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
