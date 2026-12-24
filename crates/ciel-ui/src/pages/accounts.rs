//! Playlists and liked songs from services besides Spotify, each read through its own site.

use std::{path::Path, sync::Arc};

use anyhow::Result;
use ciel_core::{accounts, model::Item};
use dioxus::prelude::*;

use crate::{
    accounts::{SITES, use_player},
    i18n::{fill, tr},
    nav::{Route, use_nav},
    pages::{
        Header,
        library::Row,
        spotify::import::{Importer, Source},
    },
    sign_in,
    state::use_runtime,
    ui::{
        states::{BUTTON, Empty, Failed, Loading, STATE},
        toast::use_toasts,
    },
    web_player::{self, SignedOut, Site},
};

/// The account signed in on a service, and the ways in and out.
#[derive(Clone, Copy)]
pub struct Session {
    pub name: Signal<Option<String>>,
    pub waiting: Signal<bool>,
    pub sign_in: Callback<()>,
    pub sign_out: Callback<()>,
}

/// Signs in on the service's own site: `open` shows it, `who` then reads the account's
/// name, and `forget` ends it.
pub fn use_account(
    site: &'static Site,
    open: impl Fn(&Path) -> Result<bool> + Clone + Send + 'static,
    who: impl Fn() -> Result<String> + Clone + Send + 'static,
    forget: impl Fn() + 'static,
) -> Session {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let mut name = use_signal({
        let runtime = runtime.clone();
        move || web_player::kept_name(&runtime, site)
    });
    let mut waiting = use_signal(|| false);
    let sign_in = use_callback({
        let runtime = runtime.clone();
        move |()| {
            if *waiting.peek() {
                return;
            }
            waiting.set(true);
            let (runtime, open, who) = (runtime.clone(), open.clone(), who.clone());
            spawn(async move {
                let done = tokio::task::spawn_blocking(move || {
                    if !open(&web_player::folder(runtime.online().profile(), site))? {
                        return anyhow::Ok(None);
                    }
                    let name = who()?;
                    web_player::keep_name(&runtime, site, Some(&name));
                    Ok(Some(name))
                })
                .await;
                waiting.set(false);
                match done {
                    Ok(Ok(Some(found))) => name.set(Some(found)),
                    Ok(Ok(None)) => {}
                    Ok(Err(problem)) => toasts.say(format!("{problem:#}")),
                    Err(problem) => eprintln!("{}: {problem}", site.key),
                }
            });
        }
    });
    let sign_out = use_callback(move |()| {
        forget();
        web_player::keep_name(&runtime, site, None);
        name.set(None);
    });
    Session {
        name,
        waiting,
        sign_in,
        sign_out,
    }
}

/// The services to bring playlists in from.
#[component]
pub fn Import() -> Element {
    let runtime = use_runtime();
    let nav = use_nav();
    rsx! {
        Header { title: tr("Import from another service"), back: true }
        div { class: "mx-(--body-gutter)",
            nav { "aria-label": tr("Import from another service"), class: "ciel-library-sections",
                for site in SITES.iter().copied() {
                    Row {
                        key: "{site.key}",
                        title: site.name,
                        detail: match web_player::signed_in(&runtime, site) {
                            true => tr("Your playlists, and import them"),
                            false => tr("Sign in to bring your playlists in"),
                        },
                        icon: "TextBadgePlus",
                        onclick: move |()| nav.go(Route::ImportFrom(site.key.to_owned())),
                    }
                }
            }
        }
    }
}

/// One service: its sign-in, then your lists to choose from.
#[component]
pub fn ImportFrom(service: String) -> Element {
    let Some((site, player)) = use_player(&service) else {
        return rsx! {};
    };
    let runtime = use_runtime();
    let nav = use_nav();
    let toasts = use_toasts();
    let (asked, forgot, closed) = (player.clone(), player.clone(), player.clone());
    let Session {
        mut name,
        waiting,
        sign_in,
        sign_out,
    } = use_account(
        site,
        move |folder| {
            // A page opened before this sign-in wouldn't know of it.
            closed.close();
            sign_in::service(folder, site.key)
        },
        move || accounts::name(|operation, variables| asked.ask(operation, variables)),
        move || forgot.forget(),
    );
    let source = use_hook(|| {
        let player = player.clone();
        Source {
            name: site.name,
            read: Arc::new(move |id: &str| {
                accounts::songs(site.key, id, |operation, variables| {
                    player.ask(operation, variables)
                })
            }),
        }
    });
    let mut found = use_resource(move || {
        let (player, runtime) = (player.clone(), runtime.clone());
        let signed_in = name.read().is_some();
        async move {
            if !signed_in {
                return None;
            }
            let asked = tokio::task::spawn_blocking(move || {
                accounts::lists(|operation, variables| player.ask(operation, variables))
                    .map_err(|problem| (problem.is::<SignedOut>(), format!("{problem:#}")))
            });
            let answer = asked.await;
            let answer = answer.unwrap_or_else(|problem| Err((false, problem.to_string())));
            if let Err((true, why)) = &answer {
                toasts.say(why.clone());
                web_player::keep_name(&runtime, site, None);
                name.set(None);
            }
            Some(answer.map(|lists| Arc::new(lists.into_iter().map(named).collect::<Vec<_>>())))
        }
    });
    let Some(who) = name() else {
        return rsx! {
            Header { title: site.name, back: true }
            div { class: STATE,
                p { class: "type-title-2-emphasized",
                    {fill("Sign in to {service}", &[("service", &site.name)])}
                }
                p { class: "type-body-tall text-secondary",
                    {fill("Ciel uses the {service} account you sign in to here.", &[("service", &site.name)])}
                }
                button { class: BUTTON, disabled: waiting(), onclick: move |_| sign_in.call(()), {tr("Sign In")} }
            }
        };
    };
    rsx! {
        Header { title: site.name, back: true }
        div { class: "mx-(--body-gutter) mb-4 flex items-center gap-3",
            span { class: "min-w-0 flex-1 truncate text-secondary", "{who}" }
            button { class: BUTTON, onclick: move |_| sign_out.call(()), {tr("Disconnect")} }
        }
        match found() {
            None | Some(None) => rsx! { Loading {} },
            Some(Some(Err((_, why)))) => rsx! {
                Failed { why, again: move |()| found.restart() }
            },
            Some(Some(Ok(playlists))) if playlists.is_empty() => rsx! {
                Empty { title: tr("No playlists yet"), detail: "" }
            },
            Some(Some(Ok(playlists))) => rsx! {
                Importer { playlists, source: source.clone(), onclose: move |()| nav.back() }
            },
        }
    }
}

/// The liked songs and the library have no name of their own.
fn named(mut list: Item) -> Item {
    match list.id.as_str() {
        "liked" => list.title = tr("Liked Songs").into(),
        "library" => list.title = tr("Library Songs").into(),
        _ => {}
    }
    list
}
