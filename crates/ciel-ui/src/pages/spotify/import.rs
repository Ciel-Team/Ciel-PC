//! Copies chosen Spotify playlists into the signed-in YouTube Music account, or signed
//! out, into playlists on this computer.

use std::{collections::HashSet, sync::Arc};

use anyhow::Result;
use ciel_core::{
    model::{Item, Track},
    youtube::YouTube,
};
use ciel_runtime::{online::Online, own_library};
use dioxus::prelude::*;
use tokio::task::{JoinSet, spawn_blocking};

use super::playlist::whole;
use crate::{spotify::Spotify, state::use_runtime, ui::states::BUTTON};

/// How many songs are looked up at once, as the phone does.
const FINDERS: usize = 4;
/// This many searches failing in a row means YouTube Music is turning them away.
const REFUSED: usize = 5;
/// YouTube takes a playlist's songs this many at a time.
const BATCH: usize = 50;

/// Each song once, in the pieces YouTube takes.
fn batches(ids: &[String]) -> Vec<Vec<String>> {
    let mut seen = HashSet::new();
    let once: Vec<String> = ids.iter().filter(|id| seen.insert(*id)).cloned().collect();
    once.chunks(BATCH).map(<[String]>::to_vec).collect()
}

/// A new private playlist of these songs. Gives its id.
pub(super) fn save(youtube: &YouTube, title: &str, ids: &[String]) -> Result<String> {
    let mut batches = batches(ids).into_iter();
    let first = batches.next().unwrap_or_default();
    let made = youtube.create_playlist(title, "Imported from Spotify with Ciel", &first)?;
    for more in batches {
        youtube.add_to_playlist(&made, &more)?;
    }
    Ok(made)
}

/// YouTube Music's songs for these, in their order, and how many have none. Nothing when
/// searches are refused.
async fn matched(
    online: &Online,
    tracks: Vec<Track>,
    mut done: impl FnMut(usize),
) -> Option<(Vec<Track>, usize)> {
    let total = tracks.len();
    let mut songs = vec![None; total];
    let mut looking = JoinSet::new();
    let mut wanted = tracks.into_iter().enumerate();
    let (mut looked, mut failures) = (0, 0);
    loop {
        while looking.len() < FINDERS
            && let Some((at, track)) = wanted.next()
        {
            let online = online.clone();
            looking.spawn_blocking(move || {
                let youtube = online.youtube();
                (
                    at,
                    youtube.and_then(|y| ciel_runtime::spotify::find(&y, &track)),
                )
            });
        }
        let Some(one) = looking.join_next().await else {
            break;
        };
        match one {
            Ok((at, Ok(song))) => {
                failures = 0;
                songs[at] = song;
            }
            Ok((_, Err(problem))) => {
                eprintln!("spotify: {problem:#}");
                failures += 1;
                if failures == REFUSED {
                    return None;
                }
            }
            Err(problem) => eprintln!("spotify: {problem}"),
        }
        looked += 1;
        done(looked);
    }
    let found: Vec<Track> = songs.into_iter().flatten().collect();
    let missing = total - found.len();
    Some((found, missing))
}

/// Imports one after another, saying how far it is. Gives the closing words.
async fn import(
    online: Online,
    spotify: Spotify,
    wanted: Vec<Item>,
    mut said: Signal<String>,
) -> String {
    let all = wanted.len();
    let (mut made, mut missing, mut failed) = (0, 0, 0);
    for (number, playlist) in wanted.into_iter().enumerate() {
        let place = format!("{} of {all}, {}", number + 1, playlist.title);
        said.set(format!("{place}: reading from Spotify"));
        let listed = spawn_blocking({
            let (spotify, id) = (spotify.clone(), playlist.id.clone());
            move || whole(&spotify, &id)
        });
        let Ok(Ok(page)) = listed.await else {
            failed += 1;
            continue;
        };
        let songs = page.tracks.len();
        let found = matched(&online, page.tracks, |done| {
            said.set(format!("{place}: {done} of {songs} songs"));
        });
        let Some((songs, gone)) = found.await else {
            return format!(
                "YouTube Music stopped answering searches. {made} of {all} imported; try the rest later."
            );
        };
        missing += gone;
        let online = online.clone();
        let saved = spawn_blocking(move || {
            anyhow::ensure!(!songs.is_empty(), "none of its songs are on YouTube Music");
            if online.cookies().is_none() {
                own_library::new_playlist(&online, &playlist.title, songs);
                return Ok(());
            }
            let ids: Vec<String> = songs.into_iter().map(|song| song.video_id).collect();
            save(&online.youtube()?, &playlist.title, &ids).map(drop)
        });
        match saved.await {
            Ok(Ok(())) => made += 1,
            _ => failed += 1,
        }
    }
    let there = match online.cookies() {
        Some(_) => "to YouTube Music",
        None => "to your library",
    };
    let mut end = format!("Imported {made} of {all} {there}.");
    if missing > 0 {
        end += &format!(" Songs not found: {missing}.");
    }
    if failed > 0 {
        end += &format!(" Playlists that failed: {failed}.");
    }
    end
}

#[component]
pub fn Importer(playlists: Arc<Vec<Item>>, onclose: EventHandler<()>) -> Element {
    let runtime = use_runtime();
    let spotify = use_context::<Spotify>();
    let mut chosen = use_signal(HashSet::<String>::new);
    let account = runtime.online().cookies().is_some();
    let mut said = use_signal(move || match account {
        true => "They arrive as private playlists.".to_owned(),
        false => "They arrive as playlists on this computer.".to_owned(),
    });
    let mut busy = use_signal(|| false);
    let picked = chosen.read().len();
    let every = picked == playlists.len();
    let start = {
        let playlists = playlists.clone();
        move |_| {
            let wanted = playlists.iter().filter(|p| chosen.peek().contains(&p.id));
            let wanted: Vec<Item> = wanted.cloned().collect();
            let (online, spotify) = (runtime.online().clone(), spotify.clone());
            busy.set(true);
            // shortcut: leaving the page stops it; move it into the app's state if that bites.
            spawn(async move {
                let end = import(online, spotify, wanted, said).await;
                said.set(end);
                busy.set(false);
            });
        }
    };
    let ids: Vec<String> = playlists.iter().map(|p| p.id.clone()).collect();
    rsx! {
        section { class: "flex flex-col gap-3 px-(--body-gutter)", "aria-label": "Import playlists",
            div { class: "flex flex-wrap items-center gap-2",
                button { class: BUTTON, disabled: busy() || picked == 0, onclick: start, "Import {picked}" }
                button { class: BUTTON, disabled: busy(),
                    onclick: move |_| match every {
                        true => chosen.write().clear(),
                        false => chosen.write().extend(ids.clone()),
                    },
                    if every { "Clear" } else { "Select All" }
                }
                button { class: BUTTON, disabled: busy(), onclick: move |_| onclose.call(()), "Done" }
            }
            p { role: "status", class: "type-callout text-secondary",
                "{said}"
                if busy() { " Stay on this page until it finishes." }
            }
            ul {
                for item in playlists.iter().cloned() {
                    li { key: "{item.id}",
                        label { class: "flex cursor-pointer items-center gap-3 rounded-row px-2 py-1.5 hover:bg-quinary",
                            input { r#type: "checkbox", disabled: busy(),
                                checked: chosen.read().contains(&item.id),
                                onchange: move |event| {
                                    if event.checked() {
                                        chosen.write().insert(item.id.clone());
                                    } else {
                                        chosen.write().remove(&item.id);
                                    }
                                },
                            }
                            if let Some(picture) = item.thumbnail.clone() {
                                img { src: picture, alt: "", class: "size-10 rounded-[5px] object-cover" }
                            }
                            span { class: "min-w-0 truncate", "{item.title}" }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn songs_go_to_youtube_once_each_and_fifty_at_a_time() {
        let ids: Vec<String> = (0..120).chain(0..3).map(|n| n.to_string()).collect();
        let sizes: Vec<usize> = super::batches(&ids).iter().map(Vec::len).collect();
        assert_eq!(sizes, [50, 50, 20]);
    }
}
