//! Home, arranged as the phone's: Top Picks, then shelves from the listening history,
//! YouTube Music's and the worldwide charts, with the add-ons' mixed in.

use std::{collections::HashSet, sync::Arc};

use ciel_core::{
    choices::feed_countries,
    feed::blend,
    model::{Item, Kind, Layout, Shelf, Track},
    player::SourceKind,
    youtube::{Chip, Feed, Library},
};
use ciel_runtime::feeds;
use dioxus::prelude::*;

use crate::i18n::tr;
use crate::{
    actions,
    load::{Load, use_page},
    nav::Route,
    state::use_runtime,
    ui::{
        header::PageHeader,
        moods::MoodShelf,
        picks::PickedForYou,
        shelf::{GridShelf, ShelfRow, TrackShelf},
        states::{Failed, Loading},
    },
};

const RECENT: &str = "Recently Played";
/// YouTube's shelves the "Listen again grid" switch turns into a grid.
const GRID_SOURCES: [&str; 2] = ["Speed dial", "Listen again"];

#[component]
pub fn Home() -> Element {
    let filter = use_signal(|| None::<Chip>);
    let (feed, again) = use_page("home".into(), |online| {
        Ok(Arc::new(online.youtube()?.home(&feed_countries())?))
    });
    let history = use_history();
    let no_chips = use_setting("hideHomeChips");
    let shown = match (filter(), feed.clone(), history) {
        (Some(chip), ..) => rsx! { Filtered { key: "{chip.params}", params: chip.params } },
        (None, Load::Failed(why), Some(history)) => rsx! {
            Failed { why: why.to_string(), again }
            // The add-ons don't need YouTube to be answering.
            Shelves { first: Arc::new(Feed::default()), history }
        },
        (None, Load::Ready(feed), Some(history)) => rsx! {
            Shelves { first: Arc::clone(&feed), history }
        },
        _ => rsx! { Loading {} },
    };
    rsx! {
        crate::ui::christmas::Snow {}
        PageHeader { title: tr("Listen now") }
        if let Load::Ready(feed) = feed && !no_chips {
            Chips { chips: feed.chips.clone(), filter }
        }
        {shown}
    }
}

/// A Home switch from Content Preference, as it was when the page opened.
fn use_setting(key: &'static str) -> bool {
    let runtime = use_runtime();
    use_hook(move || {
        let store = runtime.online().store();
        store.settings.get(key).and_then(serde_json::Value::as_bool) == Some(true)
    })
}

/// YouTube's filters for Home; picking the chosen one again clears it.
#[component]
fn Chips(chips: Vec<Chip>, filter: Signal<Option<Chip>>) -> Element {
    let mut filter = filter;
    rsx! {
        div { class: "home-chips",
            for chip in chips {
                button {
                    key: "{chip.title}",
                    "aria-pressed": "{filter.read().as_ref().is_some_and(|on| on.title == chip.title)}",
                    onclick: move |_| {
                        let on = filter.peek().as_ref().is_some_and(|on| on.title == chip.title);
                        filter.set((!on).then(|| chip.clone()));
                    },
                    "{chip.title}"
                }
            }
        }
    }
}

/// Home through one of the filters: YouTube's shelves only.
#[component]
fn Filtered(params: String) -> Element {
    let (feed, again) = use_page(format!("home chip {params}"), move |online| {
        let youtube = online.youtube()?;
        Ok(Arc::new(youtube.home_chip(&feed_countries(), &params)?))
    });
    match feed {
        Load::Waiting => rsx! { Loading {} },
        Load::Failed(why) => rsx! { Failed { why: why.to_string(), again } },
        Load::Ready(feed) => rsx! { Plain { first: Arc::clone(&feed) } },
    }
}

#[component]
fn Plain(first: ReadSignal<Arc<Feed>>) -> Element {
    let (shelves, tail) = use_parts(first);
    rsx! {
        for (place, shelf) in shelves.into_iter().enumerate() {
            ShelfRow { key: "{place}-{shelf.title}", shelf }
        }
        {tail}
    }
}

/// A feed's shelves so far, and what asks for more as the bottom comes into sight.
fn use_parts(first: ReadSignal<Arc<Feed>>) -> (Vec<Shelf>, Element) {
    let runtime = use_runtime();
    let mut more = use_signal(Vec::<Arc<Feed>>::new);
    let mut busy = use_signal(|| false);
    let last = more.read().last().cloned().unwrap_or_else(&*first);
    let has_more = last.has_more();
    let load = use_callback(move |()| {
        let last = more
            .peek()
            .last()
            .cloned()
            .unwrap_or_else(|| first.peek().clone());
        if *busy.peek() || !last.has_more() {
            return;
        }
        busy.set(true);
        let online = runtime.online().clone();
        spawn(async move {
            let got = tokio::task::spawn_blocking(move || online.youtube()?.more_home(&last)).await;
            match got {
                Ok(Ok(next)) => more.write().push(Arc::new(next)),
                Ok(Err(problem)) => eprintln!("more of Home: {problem:#}"),
                Err(problem) => eprintln!("more of Home: {problem}"),
            }
            busy.set(false);
        });
    });
    let shelves = std::iter::once(first())
        .chain(more.read().iter().cloned())
        .flat_map(|feed| feed.shelves.clone())
        .collect();
    let tail = rsx! {
        if has_more {
            div {
                class: "flex justify-center pt-9",
                onvisible: move |_| load.call(()),
                if busy() {
                    Loading {}
                }
            }
        }
    };
    (shelves, tail)
}

/// The 20 latest different songs played, when signed in; `None` until loaded.
fn use_history() -> Option<Arc<Vec<Track>>> {
    let signed_in = use_runtime().online().cookies().is_some();
    let (recent, _) = use_page("recent".into(), move |online| {
        anyhow::Ok(match signed_in {
            true => online.youtube()?.library(Library::Recent)?.data.tracks,
            false => Vec::new(),
        })
    });
    let tracks = match recent {
        Load::Waiting => return None,
        Load::Ready(tracks) => tracks,
        // Home works without it.
        Load::Failed(_) => Default::default(),
    };
    let mut seen = HashSet::new();
    let once = tracks
        .iter()
        .filter(|t| seen.insert(t.video_id.clone()))
        .take(20)
        .cloned()
        .collect();
    Some(Arc::new(once))
}

/// The artists YouTube's shelves lead with, for the add-ons to follow too.
fn recommended(shelves: &[Shelf]) -> Vec<String> {
    let items = shelves.iter().flat_map(|shelf| &shelf.items);
    let names = items.filter_map(|item| match item.kind {
        Kind::Artist => Some(item.title.clone()),
        _ => item.artists.first().map(|a| a.name.clone()),
    });
    names.take(6).collect()
}

/// YouTube's regional defaults for guests, which the other shelves replace.
fn filler(shelf: &Shelf) -> bool {
    let playlists = shelf.items.iter().all(|i| i.kind == Kind::Playlist);
    shelf.see_all.is_none() && !shelf.items.is_empty() && playlists
}

#[component]
fn Shelves(first: ReadSignal<Arc<Feed>>, history: Arc<Vec<Track>>) -> Element {
    let runtime = use_runtime();
    let (youtube, tail) = use_parts(first);
    let replay = runtime.replay().clone();
    let (own, _) = use_page("personal".into(), move |online| {
        feeds::personal(online, &replay)
    });
    let (charts, _) = use_page("charts".into(), feeds::charts);
    let (supplement, _) = use_page("supplement".into(), feeds::supplement);
    let key = use_hook(|| feeds::addon_key(runtime.online(), "home"));
    let replay = runtime.replay().clone();
    let followed = use_hook(|| recommended(&first.peek().shelves));
    let (addons, _) = use_page(key, move |online| {
        anyhow::Ok(feeds::addon_home(online, &replay, followed.clone()))
    });
    // What Content Preference hides.
    let no_picks = use_setting("hideTopPicks");
    let no_moods = use_setting("hideMoods");
    let as_grid = use_setting("homeSpeedDial");
    let guest = use_hook(|| runtime.online().cookies().is_none());
    let picked_from = Arc::new(youtube.clone());

    let mut shelves = Vec::new();
    if !history.is_empty() {
        shelves.push(Shelf {
            title: RECENT.into(),
            strapline: None,
            layout: Layout::Tracks,
            items: history.iter().map(Item::song).collect(),
            see_all: None,
        });
    }
    if let Load::Ready(own) = &own {
        shelves.extend(own.home.iter().cloned());
    }
    shelves.extend(youtube.into_iter().filter(|s| !(guest && filler(s))));
    for more in [&charts, &supplement] {
        if let Load::Ready(more) = more {
            shelves.extend(more.iter().cloned());
        }
    }
    // The history's Recently Played goes before YouTube's older one.
    let mut titles = HashSet::new();
    shelves.retain(|shelf| titles.insert(shelf.title.trim().to_lowercase()));
    if let Load::Ready(addons) = &addons {
        shelves = blend::merge(shelves, addons.to_vec());
    }

    // The grid leads, ahead of the other shelves.
    let is_source = |shelf: &Shelf| {
        let title = shelf.title.trim();
        !shelf.items.is_empty() && GRID_SOURCES.iter().any(|s| s.eq_ignore_ascii_case(title))
    };
    let grid = as_grid
        .then(|| shelves.iter().position(is_source))
        .flatten();
    let grid = grid.map(|at| shelves.remove(at));
    let mut shelves = shelves.into_iter().enumerate();
    let top: Vec<_> = shelves.by_ref().take(2).collect();
    rsx! {
        if !no_picks {
            PickedForYou { shelves: picked_from, history: history.clone() }
        }
        if let Some(shelf) = grid {
            GridShelf { shelf }
        }
        for (place, shelf) in top {
            HomeShelf { key: "{place}-{shelf.title}", shelf, history: history.clone() }
        }
        if !no_moods {
            MoodShelf {}
        }
        for (place, shelf) in shelves {
            HomeShelf { key: "{place}-{shelf.title}", shelf, history: history.clone() }
        }
        {tail}
    }
}

#[component]
fn HomeShelf(shelf: Shelf, history: Arc<Vec<Track>>) -> Element {
    if shelf.title != RECENT || history.is_empty() {
        return rsx! { ShelfRow { shelf } };
    }
    rsx! {
        TrackShelf {
            title: tr(RECENT),
            to: Route::Section(Library::Recent),
            tracks: history.to_vec(),
            source: actions::source(tr(RECENT), SourceKind::Home, None),
        }
    }
}
