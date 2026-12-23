//! The welcome's artist picker: artists you choose seed your Home, like the phone.

use std::{collections::HashSet, time::Duration};

use anyhow::Result;
use ciel_core::{
    apple::name_key,
    choices,
    feed::charts,
    model::{Item, Kind},
    pictures::sized,
};
use ciel_platform::locale;
use ciel_runtime::online::Online;
use dioxus::prelude::*;
use serde_json::{Value, json};
use tokio::task::{JoinSet, spawn_blocking};

use super::Back;
use crate::i18n::{fill, tr};
use crate::{icons::Icon, state::use_runtime, ui::artist_actions::follow, ui::toast::use_toasts};

/// How many are looked up before any is picked.
pub const START: usize = 30;
const FEWEST: usize = 3;
const MOST: usize = 12;
const MORE_PER_PICK: usize = 6;
const RELATED_PER_PICK: usize = 6;
const LOOKUPS_AT_ONCE: usize = 12;
const SEARCH_WAIT: Duration = Duration::from_millis(300);
/// Looked up after the charts' names, or alone when those are unavailable (the phone's
/// list).
const STARS: [&str; 38] = [
    "Taylor Swift",
    "The Weeknd",
    "Drake",
    "Bad Bunny",
    "Billie Eilish",
    "Ariana Grande",
    "Ed Sheeran",
    "Dua Lipa",
    "SZA",
    "Kendrick Lamar",
    "Bruno Mars",
    "Lady Gaga",
    "Post Malone",
    "Travis Scott",
    "Rihanna",
    "Beyoncé",
    "Coldplay",
    "Imagine Dragons",
    "BTS",
    "BLACKPINK",
    "Olivia Rodrigo",
    "Sabrina Carpenter",
    "Doja Cat",
    "Harry Styles",
    "Eminem",
    "Arctic Monkeys",
    "Linkin Park",
    "Shakira",
    "Karol G",
    "Peso Pluma",
    "Arijit Singh",
    "Justin Bieber",
    "Miley Cyrus",
    "Chappell Roan",
    "Tyler, The Creator",
    "Frank Ocean",
    "Lana Del Rey",
    "Metallica",
];

#[derive(Clone, Default)]
pub struct Pool {
    artists: Vec<Item>,
    finished: bool,
}

/// The YouTube Music artist answering to exactly this name, with their picture. An error
/// means the search was not answered.
fn find(online: &Online, name: &str) -> Result<Option<Item>> {
    let wanted = name_key(name);
    let found = online.youtube()?.search_artists(name)?;
    Ok(found.into_iter().find(|a| name_key(&a.title) == wanted))
}

/// "Fans might also like", from their page.
fn similar(online: &Online, id: &str) -> Vec<Item> {
    let Some(page) = online.youtube().ok().and_then(|yt| yt.artist(id).ok()) else {
        return Vec::new();
    };
    let mut seen = HashSet::from([id.to_owned()]);
    page.shelves
        .into_iter()
        .flat_map(|shelf| shelf.items)
        .filter(|item| item.kind == Kind::Artist && item.id.starts_with("UC"))
        .filter(|item| seen.insert(item.id.clone()))
        .take(RELATED_PER_PICK)
        .collect()
}

fn add(mut pool: Signal<Pool>, artist: Item) {
    if !pool.peek().artists.iter().any(|a| a.id == artist.id) {
        pool.write().artists.push(artist);
    }
}

/// Looks artists up as the phone does, until there are as many as `wanted`.
pub fn use_pool(wanted: Signal<usize>) -> Signal<Pool> {
    let runtime = use_runtime();
    let mut pool = use_signal(Pool::default);
    use_future(move || {
        let online = runtime.online().clone();
        async move {
            let country = choices::feed_countries().into_iter().next();
            let country = country.or_else(|| locale::country().map(|(code, _)| code));
            let charted =
                spawn_blocking(move || charts::artist_names(country.as_deref().unwrap_or("US")));
            let mut seen = HashSet::new();
            let names: Vec<String> = (charted.await.unwrap_or_default().into_iter())
                .chain(STARS.map(str::to_owned))
                .filter(|name| seen.insert(name_key(name)))
                .collect();
            for some in names.chunks(LOOKUPS_AT_ONCE) {
                while pool.peek().artists.len() >= *wanted.peek() {
                    tokio::time::sleep(SEARCH_WAIT).await;
                }
                let mut looking = JoinSet::new();
                for name in some {
                    let (online, name) = (online.clone(), name.clone());
                    looking.spawn_blocking(move || find(&online, &name));
                }
                // Each shows as soon as it's found, so a slow search holds nothing back.
                let mut unanswered = 0;
                while let Some(one) = looking.join_next().await {
                    match one {
                        Ok(Ok(Some(found))) => add(pool, found),
                        Ok(Err(_)) => unanswered += 1,
                        _ => {}
                    }
                }
                // YouTube Music is turning searches away, and asking on only makes that
                // last longer. Its own chart of artists is one other request.
                if unanswered == some.len() {
                    let top = spawn_blocking({
                        let online = online.clone();
                        move || online.youtube()?.top_artists()
                    });
                    if let Ok(Ok(top)) = top.await {
                        top.into_iter().for_each(|artist| add(pool, artist));
                    }
                    break;
                }
            }
            pool.write().finished = true;
        }
    });
    pool
}

#[component]
pub fn Artists(
    pool: Signal<Pool>,
    wanted: Signal<usize>,
    onback: EventHandler<()>,
    ondone: EventHandler<()>,
) -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let mut picked = use_signal(Vec::<Item>::new);
    // Similar artists to each pick, newest first, as Spotify grows its grid.
    let mut related = use_signal(Vec::<(String, Vec<Item>)>::new);
    let mut query = use_signal(String::new);
    let typed = use_memo(move || query().trim().to_owned());
    let browsing = typed.read().chars().count() < 2;
    let results = use_resource({
        let online = runtime.online().clone();
        move || {
            let (online, asked) = (online.clone(), typed());
            async move {
                if asked.chars().count() < 2 {
                    return None;
                }
                tokio::time::sleep(SEARCH_WAIT).await;
                let found = spawn_blocking({
                    let asked = asked.clone();
                    move || online.youtube()?.search_artists(&asked)
                });
                let artists = match found.await {
                    Ok(Ok(found)) => found,
                    _ => Vec::new(),
                };
                Some((asked, artists))
            }
        }
    });
    // Ignore results for text that has since changed.
    let found = results
        .read()
        .clone()
        .flatten()
        .filter(|(asked, _)| *asked == typed())
        .map(|(_, artists)| artists);
    let toggle = use_callback({
        let online = runtime.online().clone();
        move |artist: Item| {
            let id = artist.id.clone();
            if picked.peek().iter().any(|a| a.id == id) {
                picked.write().retain(|a| a.id != id);
                related.write().retain(|(from, _)| *from != id);
            } else if picked.peek().len() < MOST {
                picked.write().push(artist);
                let online = online.clone();
                spawn(async move {
                    let asked = id.clone();
                    let like = spawn_blocking(move || similar(&online, &asked)).await;
                    if let Ok(like) = like
                        && !like.is_empty()
                    {
                        related.write().retain(|(from, _)| *from != id);
                        related.write().insert(0, (id, like));
                    }
                });
            }
            let more = START + picked.peek().len() * MORE_PER_PICK;
            let now = *wanted.peek();
            wanted.set(now.max(more));
        }
    });
    let count = picked.read().len();
    let candidates: Vec<Item> = match browsing {
        true => related
            .read()
            .iter()
            .flat_map(|(_, like)| like.clone())
            .chain(pool.read().artists.clone())
            .collect(),
        false => found.clone().unwrap_or_default(),
    };
    let mut seen: HashSet<String> = picked.read().iter().map(|a| a.id.clone()).collect();
    let candidates: Vec<Item> = candidates
        .into_iter()
        .filter(|a| a.kind == Kind::Artist && seen.insert(a.id.clone()))
        .collect();
    let loading = candidates.is_empty()
        && match browsing {
            true => !pool.read().finished,
            false => found.is_none(),
        };
    let shown: Vec<(bool, Item)> = picked
        .read()
        .iter()
        .map(|a| (true, a.clone()))
        .chain(candidates.into_iter().map(|a| (false, a)))
        .collect();
    let none = !loading && shown.is_empty();
    let start = move |_| {
        let chosen = picked.peek().clone();
        let seeds: Vec<Value> = chosen
            .iter()
            .map(|a| json!({ "name": a.title, "browseId": a.id }))
            .collect();
        runtime.online().keep("seedArtists", json!(seeds));
        for artist in chosen {
            follow(&runtime, artist, true, toasts);
        }
        ondone.call(());
    };
    rsx! {
        section { class: "ciel-welcome-content ciel-artists", "aria-labelledby": "artists-title",
            Back { onback }
            h1 { id: "artists-title", {tr("Pick a few artists you love")} }
            p { {fill("Choose {FEWEST} to {MOST} and your home starts from them. {count} of {MOST} chosen.", &[("FEWEST", &FEWEST), ("MOST", &MOST), ("count", &count)])} }
            label { class: "ciel-artists-search",
                Icon { name: "Magnifyingglass", size: 18 }
                input { value: "{query}", placeholder: tr("Search artists"), "aria-label": tr("Search artists"),
                    oninput: move |event| query.set(event.value()),
                }
            }
            ul { class: "ciel-artists-grid", "aria-label": tr("Artists"),
                for (on, artist) in shown {
                    li { key: "{artist.id}",
                        button { r#type: "button", class: "ciel-artist", "aria-pressed": "{on}",
                            disabled: !on && count >= MOST,
                            onclick: {
                                move |_| toggle.call(artist.clone())
                            },
                            span { class: "ciel-artist-photo",
                                if let Some(picture) = artist.thumbnail.as_deref() {
                                    img { src: sized(picture, 240), alt: "", draggable: "false", loading: "lazy" }
                                }
                                if on {
                                    span { class: "ciel-artist-check", Icon { name: "Checkmark", size: 22 } }
                                }
                            }
                            span { class: "ciel-artist-name", "{artist.title}" }
                        }
                    }
                }
            }
            if loading {
                div { class: "ciel-artists-status", role: "status", {tr("Finding artists…")} }
            }
            if none {
                div { class: "ciel-artists-status", role: "status",
                    if browsing {
                        {tr("Ciel can’t reach YouTube Music right now. You can pick artists later.")}
                    } else {
                        {tr("No artists by that name.")}
                    }
                }
            }
            button { class: "ciel-enter", r#type: "button", disabled: count < FEWEST, onclick: start, {tr("Start listening")} }
            button { class: "ciel-later", r#type: "button", onclick: move |_| ondone.call(()), {tr("Not now")} }
        }
    }
}
