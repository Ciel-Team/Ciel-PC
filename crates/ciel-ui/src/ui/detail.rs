//! An album or playlist header: cover with glow, three info lines, then Shuffle, Play and
//! Add.

use std::sync::Arc;

use ciel_core::{
    model::{Item, Kind, ListPage, Track},
    player::{Source, SourceKind},
};
use ciel_runtime::own_library;
use dioxus::prelude::*;

use crate::i18n::tr;
use crate::{
    icons::Icon,
    state::{Heard, use_runtime},
    ui::{
        art::Art,
        cards::PlayingIndicator,
        controls::{ArtistLinks, ExplicitBadge},
        edit_playlist::EditPlaylist,
        header::BackButton,
        toast::use_toasts,
    },
};

pub const CIRCLE: &str = "grid size-9 place-items-center rounded-full border-[0.75px] border-quaternary bg-quinary text-primary disabled:opacity-40 enabled:hover:bg-quaternary";
pub const PILL: &str = "inline-flex h-9 min-w-[150px] items-center justify-center gap-1.5 rounded-pill bg-pill-bg px-3 type-title-3-emphasized text-pill disabled:opacity-40 enabled:hover:opacity-90";
/// The line under a list.
pub const FOOTER: &str = "mx-(--body-gutter) mt-[34px] px-3 pb-10 type-body-tall text-secondary";

#[component]
pub fn DetailHeader(
    page: ReadSignal<Arc<ListPage>>,
    /// What Play and Shuffle play, and where the queue says it came from.
    tracks: Vec<Track>,
    from: Source,
    /// Apple's moving cover, over the still one.
    #[props(default)]
    motion: Option<Element>,
    /// After the library button.
    #[props(default)]
    extra: Option<Element>,
    /// At the far end of the row.
    #[props(default)]
    actions: Option<Element>,
    /// Given for a playlist: yours, or saved to your library, can be changed.
    #[props(default)]
    onedit: Option<EventHandler<bool>>,
) -> Element {
    let runtime = use_runtime();
    let heard = use_context::<Heard>();
    let mut expanded = use_signal(|| false);
    let (kind, can_play) = (from.kind, !tracks.is_empty());
    let [playing_it, shuffling] = [(); 2].map(|()| (runtime.clone(), tracks.clone(), from.clone()));
    let page = page();
    let local = page.id.starts_with(own_library::PLAYLIST);
    let current = {
        let (entries, at) = &*heard.queue.read();
        let source = entries.get(*at).and_then(|entry| entry.source.as_ref());
        source.is_some_and(|s| s.kind == kind && s.id.as_deref() == Some(page.id.as_str()))
    };
    let playing = heard.now.read().playing;
    let line = [page.subtitle.as_str(), page.meta.as_str()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    let about = page.description.clone().filter(|about| !about.is_empty());
    rsx! {
        div { class: "mx-(--body-gutter) pt-5 max-md:pt-4", BackButton {} }
        div { class: "mx-(--body-gutter) mb-10 grid grid-cols-[auto_minmax(0,1fr)] grid-rows-[auto_1fr_auto] gap-x-[34px] pt-5 [grid-template-areas:'artwork_headings'_'artwork_description'_'artwork_actions'] max-md:grid-cols-[1fr] max-md:grid-rows-[auto] max-md:justify-items-center max-md:pt-3 max-md:text-center max-md:[grid-template-areas:'artwork'_'headings'_'actions'_'description']",
            div { class: "relative w-[270px] self-start rounded-artwork-lg shadow-[0_10px_20px_0_var(--radiosityShadowColor)] [grid-area:artwork] max-lg:w-[220px] max-md:w-[min(270px,70vw)]",
                if page.thumbnail.is_some() {
                    div { class: "absolute inset-0 -z-1 scale-88 opacity-30 blur-[20px] saturate-200", "aria-hidden": "true",
                        Art { src: page.thumbnail.clone(), width: 80, radius: "var(--radius-artwork-large)", class: "w-full" }
                    }
                }
                Art { src: page.thumbnail.clone(), width: 600, radius: "var(--radius-artwork-large)", class: "w-full" }
                {motion}
                if current {
                    PlayingIndicator { playing, class: "pointer-events-none absolute right-3 bottom-3 z-2" }
                }
            }
            div { class: "flex flex-col pt-[37px] [grid-area:headings] max-md:items-center max-md:pt-5",
                h1 { class: "flex items-center type-large-title-emphasized leading-[30px] max-md:justify-center",
                    "{page.title}"
                    if page.explicit {
                        ExplicitBadge { size: 16 }
                    }
                }
                if !page.artists.is_empty() {
                    div { class: "type-large-title leading-[30px] text-primary",
                        ArtistLinks { artists: page.artists.clone() }
                    }
                }
                div { class: "mt-1 type-callout-emphasized text-secondary", "{line}" }
            }
            if let Some(about) = about {
                div { class: "mt-[38px] flex max-w-[440px] items-end type-body-tall text-secondary [grid-area:description] max-md:mt-5",
                    p { class: if expanded() { "min-w-0 whitespace-pre-line" } else { "min-w-0 line-clamp-3" }, "{about}" }
                    if !expanded() && about.chars().count() > 180 {
                        button {
                            class: "shrink-0 ps-[5px] type-subhead-emphasized text-primary",
                            onclick: move |_| expanded.set(true),
                            "MORE"
                        }
                    }
                }
            }
            div { class: "mt-3.5 flex flex-wrap items-center gap-3.5 self-end [grid-area:actions] max-md:mt-5 max-md:justify-center",
                button { class: CIRCLE, "aria-label": tr("Shuffle"), disabled: !can_play,
                    onclick: move |_| {
                        let (runtime, tracks, from) = &shuffling;
                        runtime.shuffle_list(tracks.clone(), from.clone());
                    },
                    Icon { name: "Shuffle", size: 18 }
                }
                button { class: PILL, disabled: !can_play,
                    onclick: move |_| {
                        let (runtime, tracks, from) = &playing_it;
                        runtime.play_list(tracks.clone(), 0, from.clone());
                    },
                    Icon { name: "PlayFill", size: 18 }
                    span { {tr("Play")} }
                }
                // A playlist of this computer's is in the library already.
                if !local {
                    Keep { page: page.clone(), kind, onedit: onedit.filter(|_| !page.owned) }
                }
                if let Some(onsaved) = onedit.filter(|_| local || page.owned) {
                    EditPlaylist { page: page.clone(), onsaved }
                }
                {extra}
                if actions.is_some() {
                    div { class: "flex items-center gap-2.5 md:ml-auto", {actions} }
                }
            }
        }
    }
}

/// Deletes a playlist. It asks once more first.
#[component]
pub fn DeletePlaylist(#[props(default)] disabled: bool, onconfirm: EventHandler<()>) -> Element {
    let mut confirming = use_signal(|| false);
    rsx! {
        button {
            r#type: "button",
            class: if confirming() { PILL } else { CIRCLE },
            "aria-label": tr("Delete playlist"),
            title: tr("Delete playlist"),
            disabled,
            onblur: move |_| confirming.set(false),
            onclick: move |_| {
                if !*confirming.peek() {
                    confirming.set(true);
                    return;
                }
                onconfirm.call(());
            },
            Icon { name: "Xmark", size: 16 }
            if confirming() {
                span { {tr("Delete Playlist")} }
            }
        }
    }
}

/// Adds the list to the library: the account's when signed in, else this computer's.
#[component]
fn Keep(
    page: ReadSignal<Arc<ListPage>>,
    kind: SourceKind,
    onedit: Option<EventHandler<bool>>,
) -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let signed_in = runtime.online().cookies().is_some();
    let mut busy = use_signal(|| false);
    let mut kept = use_signal({
        let runtime = runtime.clone();
        move || match signed_in {
            true => page.peek().library.as_ref().map(|library| library.saved),
            false => {
                let id = &page.peek().id;
                let own = own_library::read(runtime.online());
                Some(own.saved.iter().any(|item| item.id == *id))
            }
        }
    });
    let Some(saved) = kept() else {
        return rsx! {};
    };
    let label = if saved {
        tr("Remove from Library")
    } else {
        tr("Add to Library")
    };
    let glyph = if saved { "Checkmark" } else { "Plus" };
    let toggle = move |_| {
        let page = page();
        if !signed_in {
            let item = Item {
                kind: match kind {
                    SourceKind::Album => Kind::Album,
                    _ => Kind::Playlist,
                },
                id: page.id.clone(),
                title: page.title.clone(),
                subtitle: page.subtitle.clone(),
                artists: page.artists.clone(),
                thumbnail: page.thumbnail.clone(),
                explicit: page.explicit,
                ..Item::default()
            };
            own_library::toggle_saved(runtime.online(), item);
            kept.set(Some(!saved));
            return;
        }
        let Some(library) = page.library.clone() else {
            return;
        };
        busy.set(true);
        let online = runtime.online().clone();
        spawn(async move {
            let done = tokio::task::spawn_blocking(move || {
                online.youtube()?.set_saved(&library.playlist_id, !saved)
            });
            match done.await {
                Ok(Ok(())) => kept.set(Some(!saved)),
                _ => toasts.say(tr("Couldn’t update your library")),
            }
            busy.set(false);
        });
    };
    rsx! {
        button {
            class: CIRCLE,
            "aria-label": label,
            "aria-pressed": "{saved}",
            title: if saved { tr("In your library") } else { tr("Add to Library") },
            disabled: busy(),
            onclick: toggle,
            Icon { name: glyph, size: 18 }
        }
        if saved && kind == SourceKind::Playlist {
            if let Some(onsaved) = onedit {
                EditPlaylist { page: page(), onsaved }
            }
        }
    }
}
