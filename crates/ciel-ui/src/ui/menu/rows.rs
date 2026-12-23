//! The song menu's first page: quick actions, song actions and info links.

use ciel_core::{
    links::{self, Preview},
    model::Track,
};
use ciel_runtime::{own_library, player::local};
use dioxus::prelude::*;

use super::{Page, account, extras, pages, playing, rate};
use crate::i18n::tr;
use crate::{
    icons::Icon,
    nav::use_nav,
    state::{SavedChanged, SearchText, use_runtime},
    ui::{
        downloading,
        popover::{MenuItem, MenuQuickAction, MenuSeparator, QueueItems},
        song_info::SongInfo,
        toast::use_toasts,
    },
};

/// The song's public link, when it has one.
fn share_link(track: &Track) -> Option<String> {
    let album = track.album.as_ref().and_then(|a| a.id.as_deref());
    links::share(
        "song",
        &track.video_id,
        Preview {
            title: &track.title,
            by: &track.artist_line(),
            art: track.thumbnail.as_deref().unwrap_or_default(),
            album: album.unwrap_or_default(),
        },
    )
}

/// Like, Dislike and Share, side by side.
#[component]
pub(super) fn Quick(track: Track, signed: bool, liked: bool, onclose: EventHandler<()>) -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let mut changed = use_context::<SavedChanged>().0;
    let youtube = local::is_youtube(&track.video_id);
    let star = if liked { "StarFill" } else { "Star" };
    let address = ciel_core::youtube::web_address(&track.video_id);
    let link = share_link(&track).unwrap_or(address);
    let [up, down] = [(); 2].map(|()| (runtime.clone(), track.clone()));
    rsx! {
        div { class: "grid auto-cols-fr grid-flow-col gap-1 px-0.5 py-0.5",
            MenuQuickAction {
                icon: rsx! { Icon { name: star, size: 18 } },
                label: tr("Like"),
                active: liked,
                onselect: move |()| {
                    // Signed out, and for a song from this computer, the like stays here.
                    match signed {
                        true => rate(up.0.clone(), up.1.clone(), (!liked).then_some(true), toasts, changed),
                        false => {
                            own_library::toggle_liked(up.0.online(), up.1.clone());
                            *changed.write() += 1;
                        }
                    }
                    onclose.call(());
                },
            }
            MenuQuickAction {
                icon: rsx! { extras::BrokenHeart {} },
                label: tr("Dislike"),
                disabled: !signed,
                onselect: move |()| {
                    rate(down.0.clone(), down.1.clone(), Some(false), toasts, changed);
                    onclose.call(());
                },
            }
            MenuQuickAction {
                icon: rsx! { Icon { name: "SquareAndArrowUp", size: 18 } },
                label: tr("Share"),
                disabled: !youtube,
                onselect: move |()| {
                    crate::actions::copy_text(&link);
                    toasts.say(tr("Link copied"));
                    onclose.call(());
                },
            }
        }
    }
}

/// Playlists, radio, the queue, downloads and history.
#[component]
pub(super) fn Actions(
    track: Track,
    signed: bool,
    /// This is the player's menu, over the song playing.
    playing: bool,
    onpage: EventHandler<Page>,
    onclose: EventHandler<()>,
) -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let changed = use_context::<SavedChanged>().0;
    let youtube = local::is_youtube(&track.video_id);
    let downloaded = downloading::downloaded(&runtime, &track.video_id).is_some();
    // Signed out, playlists are this computer's.
    let own = runtime.online().cookies().is_none();
    let removal = track
        .removal
        .clone()
        .filter(|_| (signed || own) && !playing);
    let listened = track.history_token.clone().filter(|_| signed && !playing);
    let [unlisting, forgetting, radio, queue] = [(); 4].map(|()| (runtime.clone(), track.clone()));
    rsx! {
        if signed || own {
            MenuSeparator {}
            MenuItem {
                symbol: "TextBadgePlus",
                trailing: rsx! { Icon { name: "ChevronRight", size: 14 } },
                onselect: move |()| onpage.call(Page::Playlists),
                {tr("Add to playlist")}
            }
        }
        if let Some(row) = removal {
            MenuItem {
                symbol: "TextBadgeMinus",
                onselect: move |()| {
                    onclose.call(());
                    account::unlist(unlisting.0.clone(), unlisting.1.clone(), row.clone(), toasts, changed);
                },
                {tr("Remove from this playlist")}
            }
        }
        MenuSeparator {}
        if youtube {
            MenuItem {
                symbol: "DotRadiowavesLeftAndRight",
                onselect: move |()| {
                    radio.0.player().start_radio(radio.1.clone());
                    onclose.call(());
                },
                {"Start radio"}
            }
        }
        QueueItems {
            onadd: move |next: bool| {
                queue.0.add(vec![queue.1.clone()], next);
                toasts.say(if next { tr("Playing next") } else { tr("Added to queue") });
                onclose.call(());
            },
        }
        if downloading::savable(&track.video_id) || downloaded {
            downloading::Row { track: track.clone(), onclose: move |()| onclose.call(()) }
        }
        if let Some(token) = listened {
            MenuItem {
                symbol: "ClockArrowTriangleheadCounterclockwiseRotate90",
                onselect: move |()| {
                    onclose.call(());
                    account::forget(forgetting.0.clone(), token.clone(), toasts, changed);
                },
                {tr("Remove from history")}
            }
        }
    }
}

/// The album, the artist, the song's details and reporting.
#[component]
pub(super) fn About(track: Track, playing: bool, onclose: EventHandler<()>) -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let SongInfo(mut about) = use_context();
    let nav = use_nav();
    let search = use_context::<SearchText>();
    let youtube = local::is_youtube(&track.video_id);
    // The player's menu offers the album even before one is known.
    let has_album = youtube && (track.album.is_some() || playing);
    let has_artist = youtube && !track.artists.is_empty();
    let album = track
        .album
        .as_ref()
        .map_or_else(String::new, |a| a.name.clone());
    let artists = track.artist_line();
    // The canvas page takes the short link, without the preview a shared one carries.
    let canvas = links::share("song", &track.video_id, Preview::default()).filter(|_| youtube);
    let [opening, crediting] = [(); 2].map(|()| (runtime.clone(), track.clone()));
    let info_of = track.clone();
    rsx! {
        if has_album {
            MenuItem {
                symbol: "Opticaldisc",
                description: album,
                onselect: move |()| {
                    onclose.call(());
                    pages::album(opening.0.clone(), opening.1.clone(), nav, search);
                },
                {tr("Open album")}
            }
        }
        if has_artist {
            MenuItem {
                symbol: "MusicMicrophone",
                description: artists.clone(),
                onselect: move |()| {
                    onclose.call(());
                    pages::artist(crediting.0.clone(), crediting.1.clone(), nav, search);
                },
                {tr("Open artist")}
            }
        }
        MenuItem {
            symbol: "InfoCircle",
            onselect: move |()| {
                onclose.call(());
                about.set(Some(info_of.clone()));
            },
            {tr("Song Info")}
        }
        if let Some(song) = canvas {
            MenuItem {
                symbol: "Video",
                onselect: move |()| {
                    onclose.call(());
                    crate::actions::copy_text(&song);
                    match ciel_platform::open::link("https://canvas.ciel.party") {
                        Ok(()) => toasts.say(tr("Song link copied. Paste it on the page with your video.")),
                        Err(_) => toasts.say(tr("Link copied. Couldn’t open the browser")),
                    }
                },
                {tr("Submit Live Canvas")}
            }
        }
        if youtube {
            playing::Report { track: track.clone(), onclose: move |()| onclose.call(()) }
        }
    }
}
