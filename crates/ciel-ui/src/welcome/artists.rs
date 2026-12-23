//! The welcome's artist picker: artists you choose seed your Home, like the phone.

use std::{collections::HashSet, time::Duration};

use ciel_core::{
    choices,
    model::{Item, Kind},
    pictures::sized,
};
use ciel_platform::locale;
use ciel_runtime::{online::Online, radio};
use dioxus::prelude::*;
use serde_json::{Value, json};
use tokio::task::spawn_blocking;

use super::Back;
use crate::{icons::Icon, state::use_runtime, ui::artist_actions::follow, ui::toast::use_toasts};

/// How many are looked up before any is picked.
pub const START: usize = 30;
const FEWEST: usize = 3;
const MOST: usize = 12;
const MORE_PER_PICK: usize = 3;
const RELATED_PER_PICK: usize = 6;
const LOOKUPS_AT_ONCE: usize = 12;
const CHART_WAIT: Duration = Duration::from_secs(6);
const SEARCH_WAIT: Duration = Duration::from_millis(300);
/// Used when the charts are slow or unavailable, so the grid is still full (the phone's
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

/// The first credited name of a chart entry ("A & B", "A feat. C", "A, B").
fn lead(credit: &str) -> String {
    let before = credit.split([',', '&']).next().unwrap_or_default();
    let joins = ["feat", "feat.", "ft", "ft.", "x", "with"];
    before
        .split_whitespace()
        .take_while(|word| !joins.contains(&word.to_lowercase().as_str()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// shortcut: accents must match too; version 2 ignored them.
fn plain(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    words.join(" ").to_lowercase()
}

/// The YouTube Music artist answering to exactly this name, with their picture.
fn find(online: &Online, name: &str) -> Option<Item> {
    let found = online.youtube().ok()?.search(name).ok()?;
    let wanted = plain(name);
    let mut all = found.top.into_iter().chain(found.artists);
    all.find(|item| item.kind == Kind::Artist && plain(&item.title) == wanted)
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

/// Looks artists up until there are as many as `wanted`, each showing as it's found.
pub fn use_pool(wanted: Signal<usize>) -> Signal<Pool> {
    let runtime = use_runtime();
    let mut pool = use_signal(Pool::default);
    use_future(move || {
        let online = runtime.online().clone();
        async move {
            let country = choices::feed_countries().into_iter().next();
            let country = country.or_else(|| locale::country().map(|(code, _)| code));
            let chart = spawn_blocking({
                let online = online.clone();
                move || radio::charts(&online.youtube()?, country.as_deref().unwrap_or("US"))
            });
            let chart = match tokio::time::timeout(CHART_WAIT, chart).await {
                Ok(Ok(Ok(songs))) => songs,
                _ => Vec::new(),
            };
            let mut seen = HashSet::new();
            let names: Vec<String> = chart
                .iter()
                .map(|song| lead(&song.artist))
                .chain(STARS.map(str::to_owned))
                .filter(|name| !name.is_empty() && seen.insert(plain(name)))
                .collect();
            for some in names.chunks(LOOKUPS_AT_ONCE) {
                while pool.peek().artists.len() >= *wanted.peek() {
                    tokio::time::sleep(SEARCH_WAIT).await;
                }
                let looking: Vec<_> = some
                    .iter()
                    .map(|name| {
                        let (online, name) = (online.clone(), name.clone());
                        spawn_blocking(move || find(&online, &name))
                    })
                    .collect();
                for one in looking {
                    if let Ok(Some(found)) = one.await
                        && !pool.peek().artists.iter().any(|a| a.id == found.id)
                    {
                        pool.write().artists.push(found);
                    }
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
                    move || online.youtube()?.search(&asked)
                });
                let artists = match found.await {
                    Ok(Ok(found)) => found.artists,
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
            h1 { id: "artists-title", "Pick a few artists you love" }
            p { "Choose {FEWEST} to {MOST} and your home starts from them. {count} of {MOST} chosen." }
            label { class: "ciel-artists-search",
                Icon { name: "Magnifyingglass", size: 18 }
                input { value: "{query}", placeholder: "Search artists", "aria-label": "Search artists",
                    oninput: move |event| query.set(event.value()),
                }
            }
            ul { class: "ciel-artists-grid", "aria-label": "Artists",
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
                div { class: "ciel-artists-status", role: "status", "Finding artists…" }
            }
            if none {
                div { class: "ciel-artists-status", role: "status",
                    if browsing {
                        "Ciel can’t reach YouTube Music right now. You can pick artists later."
                    } else {
                        "No artists by that name."
                    }
                }
            }
            button { class: "ciel-enter", r#type: "button", disabled: count < FEWEST, onclick: start, "Start listening" }
            button { class: "ciel-later", r#type: "button", onclick: move |_| ondone.call(()), "Not now" }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_chart_credit_leads_with_its_first_name() {
        for (credit, first) in [
            ("Drake & Future", "Drake"),
            ("SZA feat. Kendrick Lamar", "SZA"),
            ("Tiësto x Ava Max", "Tiësto"),
            ("Jessie Ware, Sampha", "Jessie Ware"),
            ("Lil Nas X", "Lil Nas"),
            ("Dexys", "Dexys"),
        ] {
            assert_eq!(super::lead(credit), first);
        }
    }
}
