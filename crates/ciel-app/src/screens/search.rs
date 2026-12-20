//! Search: suggestions while typing, then the results grouped by kind, as today.
//!
//! Or YouTube itself or the add-ons, as one list of songs.

use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering::Relaxed},
};

use ciel_core::{
    model::{CategoryGroup, Item, Kind, Layout, SearchResults, Shelf, Track},
    player::{Source, SourceKind},
};
use slint::{ComponentHandle, Model, ModelRc};

use super::{Screen, addons, browse, card, list, pages, song, track};
use crate::{App, CategoryGroup as GroupRow, Completion, Find};

pub fn join(app: &App, screen: &Screen) {
    let view = app.global::<Find>();
    // Counts searches and suggestions, so a slow answer never covers a newer one.
    let (asked, typed) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicU32::new(0)));
    let on = screen.clone();
    view.on_search(move |words| search(&on, &asked, words.trim()));
    let on = screen.clone();
    view.on_suggest(move |words| suggest(&on, &typed, words.trim()));
    let on = screen.clone();
    view.on_play(move |at| play(&on, at as usize));
    let on = screen.clone();
    view.on_load_groups(move || load_groups(&on));
}

fn search(screen: &Screen, asked: &Arc<AtomicU32>, words: &str) {
    let app = screen.window.unwrap();
    let view = app.global::<Find>();
    view.set_searched(words.into());
    view.set_problem("".into());
    view.set_top(ModelRc::default());
    view.set_shelves(ModelRc::default());
    view.set_videos(ModelRc::default());
    if words.is_empty() {
        return;
    }
    view.set_searching(true);
    let number = asked.fetch_add(1, Relaxed) + 1;
    let (newest, songs, words) = (asked.clone(), screen.songs.clone(), words.to_owned());
    let scope = view.get_scope();
    if scope != "music" {
        let site = scope == "youtube";
        return screen.away(
            move |online| match site {
                true => online.youtube()?.search_site(&words),
                false => addons::search(online, &words),
            },
            move |app, videos: anyhow::Result<Vec<Track>>| {
                if newest.load(Relaxed) != number {
                    return;
                }
                let view = app.global::<Find>();
                view.set_searching(false);
                match videos {
                    Ok(videos) => {
                        view.set_videos(list(videos.iter().map(song)));
                        songs.know(videos);
                    }
                    Err(problem) => view.set_problem(format!("{problem:#}").into()),
                }
            },
        );
    }
    screen.ask(
        move |youtube| youtube.search(&words),
        move |app, results| {
            if newest.load(Relaxed) != number {
                return;
            }
            let view = app.global::<Find>();
            view.set_searching(false);
            match results {
                Ok(results) => {
                    let all = results
                        .top
                        .iter()
                        .chain(&results.songs)
                        .chain(&results.videos);
                    songs.know(all.filter_map(track));
                    view.set_top(list(results.top.iter().map(top)));
                    view.set_shelves(list(shelves(results).iter().map(pages::shelf)));
                }
                Err(problem) => view.set_problem(format!("{problem:#}").into()),
            }
        },
    );
}

/// Plays YouTube's list from the video picked.
fn play(screen: &Screen, at: usize) {
    let app = screen.window.unwrap();
    let view = app.global::<Find>();
    let videos = view.get_videos();
    let known = |video: crate::Item| screen.songs.get(&video.id);
    let videos: Vec<Track> = videos.iter().filter_map(known).collect();
    let source = Source {
        title: view.get_searched().into(),
        kind: SourceKind::Search,
        id: None,
    };
    let play = move |queue: &mut ciel_core::player::Queue, _| queue.play_list(videos, at, &source);
    screen.player.edit(play);
}

/// A best match says what it is, then who by, as today: "Song · Radiohead".
fn top(item: &Item) -> crate::Item {
    let kind = match item.kind {
        Kind::Song => "Song",
        Kind::Video => "Video",
        Kind::Album => "Album",
        Kind::Playlist => "Playlist",
        Kind::Artist => "Artist",
        Kind::Episode => "Episode",
        Kind::Podcast => "Podcast",
        Kind::Unknown => "",
    };
    let by: Vec<&str> = item
        .artists
        .iter()
        .map(|artist| artist.name.as_str())
        .collect();
    let by = if item.kind == Kind::Artist {
        String::new()
    } else {
        by.join(", ")
    };
    let line: Vec<&str> = [kind, by.as_str()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect();
    crate::Item {
        detail: line.join(" · ").into(),
        ..card(item)
    }
}

/// Today's order: artists, albums, songs, playlists, then videos.
fn shelves(results: SearchResults) -> Vec<Shelf> {
    let shelf = |title: &str, items: Vec<Item>, layout| Shelf {
        title: title.into(),
        strapline: None,
        layout,
        items,
        see_all: None,
    };
    let all = [
        shelf("Artists", results.artists, Layout::Circle),
        shelf("Albums", results.albums, Layout::Square),
        shelf("Songs", results.songs, Layout::Tracks),
        shelf("Playlists", results.playlists, Layout::Square),
        shelf("Videos", results.videos, Layout::Video),
    ];
    all.into_iter()
        .filter(|shelf| !shelf.items.is_empty())
        .collect()
}

fn suggest(screen: &Screen, typed: &Arc<AtomicU32>, words: &str) {
    let number = typed.fetch_add(1, Relaxed) + 1;
    let app = screen.window.unwrap();
    let view = app.global::<Find>();
    if words.is_empty() {
        view.set_completions(ModelRc::default());
        view.set_suggested(ModelRc::default());
        return;
    }
    let (newest, songs, words) = (typed.clone(), screen.songs.clone(), words.to_owned());
    screen.ask(
        move |youtube| youtube.suggestions(&words),
        move |app, found| {
            let Ok(found) = found else { return };
            if newest.load(Relaxed) != number {
                return;
            }
            let view = app.global::<Find>();
            let completions = found.queries.iter().map(|query| Completion {
                typed: query.typed.as_str().into(),
                rest: query.rest.as_str().into(),
                text: query.text.as_str().into(),
            });
            view.set_completions(list(completions));
            songs.know(found.items.iter().filter_map(track));
            view.set_suggested(list(found.items.iter().map(card)));
        },
    );
}

fn load_groups(screen: &Screen) {
    screen.ask(
        |youtube| youtube.categories(),
        |app, groups| {
            let Ok(groups) = groups else { return };
            let rows = groups.iter().map(|group: &CategoryGroup| GroupRow {
                title: if group.title.is_empty() {
                    "Browse Categories"
                } else {
                    &group.title
                }
                .into(),
                categories: list(browse::categories(std::slice::from_ref(group))),
            });
            app.global::<Find>().set_groups(list(rows));
        },
    );
}
