//! A playlist kept on this computer.

use std::sync::Arc;

use ciel_core::{
    model::{ListPage, Removal, Track},
    player::SourceKind,
};
use ciel_runtime::own_library;
use dioxus::prelude::*;

use crate::{
    actions,
    nav::use_nav,
    state::{SavedChanged, use_runtime},
    ui::{
        detail::{DeletePlaylist, DetailHeader},
        states::Empty,
        tracks::TrackList,
    },
};

/// A playlist kept on this computer.
#[component]
pub fn Kept(id: String) -> Element {
    let runtime = use_runtime();
    let nav = use_nav();
    // Read again after a song is taken out, or the playlist is changed.
    let mut changed = use_context::<SavedChanged>().0;
    changed();
    let Some(list) = own_library::playlist(runtime.online(), &id) else {
        return rsx! { Empty { title: "This playlist is gone", detail: "" } };
    };
    let tracks: Vec<Track> = list
        .songs
        .iter()
        .map(|song| Track {
            removal: Some(Removal {
                playlist_id: id.clone(),
                set_video_id: song.video_id.clone(),
            }),
            ..song.clone()
        })
        .collect();
    let mut page = ListPage {
        id: id.clone(),
        title: list.title.clone(),
        subtitle: "On this computer".into(),
        meta: format!("Songs: {}", tracks.len()),
        description: None,
        thumbnail: list.card().thumbnail,
        artists: Vec::new(),
        explicit: false,
        library: None,
        tracks: Vec::new(),
        playlist_id: None,
        more: Vec::new(),
        owned: false,
    };
    if let Some(look) = own_library::look(runtime.online(), &id) {
        look.dress(&mut page);
    }
    let page = Arc::new(page);
    let from = actions::source(&list.title, SourceKind::Playlist, Some(&id));
    rsx! {
        DetailHeader {
            page,
            tracks: tracks.clone(),
            from: from.clone(),
            onedit: move |_| changed += 1,
            extra: rsx! {
                DeletePlaylist {
                    onconfirm: move |()| {
                        own_library::delete(runtime.online(), &id);
                        nav.back();
                    },
                }
            },
        }
        if tracks.is_empty() {
            Empty { title: "No songs yet", detail: "Add songs from any song’s menu." }
        } else {
            TrackList { tracks, source: from }
        }
    }
}
