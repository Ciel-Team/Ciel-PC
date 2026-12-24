//! The card's "Add to playlist" page: YouTube Music's playlists when signed in, else this
//! computer's.

use ciel_core::model::Track;
use ciel_runtime::own_library;
use dioxus::prelude::*;

use super::glyph::*;
use crate::i18n::tr;
use crate::state::{SavedChanged, use_runtime};

#[derive(Clone, PartialEq)]
enum Target {
    Account(String),
    Own(String),
}

#[component]
pub(super) fn Lists(track: Track, onback: EventHandler<()>) -> Element {
    let runtime = use_runtime();
    let account = runtime.online().cookies().is_some();
    let found = use_resource({
        let (runtime, id) = (runtime.clone(), track.video_id.clone());
        move || {
            let (online, id) = (runtime.online().clone(), id.clone());
            async move {
                if !account {
                    let kept = own_library::read(&online).playlists.into_iter();
                    let named = kept.map(|list| (list.title.clone(), Target::Own(list.page_id())));
                    return Some(named.collect::<Vec<_>>());
                }
                let asked =
                    tokio::task::spawn_blocking(move || online.youtube()?.own_playlists(&id));
                let theirs = asked.await.ok()?.ok()?.into_iter();
                let named = theirs.filter_map(|one| Some((one.name, Target::Account(one.id?))));
                Some(named.collect())
            }
        }
    });
    let note = |text: &str| rsx! { div { class: "pl-empty", "{text}" } };
    rsx! {
        div { class: "pl-header",
            button { class: "pl-back", title: tr("Back"), "aria-label": tr("Back"),
                onclick: move |_| onback.call(()),
                Lines { d: BACK, size: 16 }
            }
            span { class: "pl-title", {tr("Add to playlist")} }
        }
        div { class: "pl-list",
            match found() {
                None => note(tr("Loading…")),
                Some(None) => note(tr("Couldn’t get your playlists.")),
                Some(Some(lists)) if lists.is_empty() => note(tr("No playlists yet")),
                Some(Some(lists)) => rsx! {
                    for (name, target) in lists {
                        Row { key: "{name}", name, target, track: track.clone() }
                    }
                },
            }
        }
    }
}

/// A playlist, which says how adding the song to it went.
#[component]
fn Row(name: String, target: Target, track: Track) -> Element {
    let runtime = use_runtime();
    let mut changed = use_context::<SavedChanged>().0;
    // Not asked, being added, or whether it was.
    let mut said = use_signal(|| None::<Option<bool>>);
    let add = move |_| {
        said.set(Some(None));
        let (online, target, track) = (runtime.online().clone(), target.clone(), track.clone());
        spawn(async move {
            let done = tokio::task::spawn_blocking(move || match target {
                Target::Account(id) => online
                    .youtube()
                    .and_then(|youtube| youtube.add_to_playlist(&id, &[track.video_id]))
                    .is_ok(),
                Target::Own(page) => {
                    own_library::add_to(&online, &page, vec![track]);
                    true
                }
            })
            .await;
            said.set(Some(Some(done.unwrap_or(false))));
            *changed.write() += 1;
        });
    };
    rsx! {
        button { class: "menu-item", disabled: matches!(said(), Some(None | Some(true))), onclick: add,
            Lines { d: LIST, width: "1.85" }
            span { class: "pl-row-name", "{name}" }
            if let Some(how) = said() {
                span { class: "pl-row-done",
                    match how {
                        None => tr("Adding…"),
                        Some(true) => tr("Added"),
                        Some(false) => tr("Failed"),
                    }
                }
            }
        }
    }
}
