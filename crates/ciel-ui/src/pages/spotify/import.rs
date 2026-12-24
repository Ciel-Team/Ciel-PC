//! Copies chosen playlists, from Spotify or another service, into the signed-in YouTube
//! Music account, or signed out, into playlists on this computer.

use std::{collections::HashSet, sync::Arc};

use anyhow::Result;
use ciel_core::{
    model::{Item, Track},
    youtube::YouTube,
};
use ciel_runtime::{online::Online, own_library};
use dioxus::prelude::*;
use tokio::task::{JoinSet, spawn_blocking};

use crate::i18n::{fill, tr};
use crate::{state::use_runtime, ui::states::BUTTON};

/// A list's songs. Waits, so it is called away from the window.
pub type Read = dyn Fn(&str) -> Result<Vec<Track>> + Send + Sync;

/// Where the playlists are read from.
#[derive(Clone)]
pub struct Source {
    /// As people know it.
    pub name: &'static str,
    pub read: Arc<Read>,
}

impl PartialEq for Source {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

/// How many songs are looked up at once. More gets the connection refused sooner.
const FINDERS: usize = 2;
/// This many searches failing means YouTube Music is turning them away. What was found is
/// kept, so trying again carries on from there.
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
fn save(youtube: &YouTube, title: &str, ids: &[String], service: &str) -> Result<String> {
    let mut batches = batches(ids).into_iter();
    let first = batches.next().unwrap_or_default();
    let about = fill(
        "Imported from {service} with Ciel",
        &[("service", &service)],
    );
    let made = youtube.create_playlist(title, &about, &first)?;
    for more in batches {
        youtube.add_to_playlist(&made, &more)?;
    }
    Ok(made)
}

/// Makes a playlist of these YouTube Music songs: a private one on the account, or signed
/// out, one on this computer. Gives the page to open.
pub(super) fn playlist_of(
    online: &Online,
    title: &str,
    songs: Vec<Track>,
    service: &str,
) -> Result<String> {
    anyhow::ensure!(!songs.is_empty(), "none of its songs are on YouTube Music");
    if online.cookies().is_none() {
        return Ok(own_library::new_playlist(online, title, songs));
    }
    let ids: Vec<String> = songs.into_iter().map(|song| song.video_id).collect();
    Ok(format!(
        "VL{}",
        save(&online.youtube()?, title, &ids, service)?
    ))
}

/// YouTube Music's songs for these, in their order, and how many have none. Nothing when
/// searches are refused.
pub(super) async fn matched(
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
            looking.spawn_blocking(move || (at, ciel_runtime::spotify::find(&online, &track)));
        }
        let Some(one) = looking.join_next().await else {
            break;
        };
        match one {
            Ok((at, Ok(song))) => songs[at] = song,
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
    source: Source,
    wanted: Vec<Item>,
    mut said: Signal<String>,
) -> String {
    let all = wanted.len();
    let (mut made, mut missing, mut failed) = (0, 0, 0);
    for (number, playlist) in wanted.into_iter().enumerate() {
        let place = fill(
            "{number} of {all}, {name}",
            &[
                ("number", &(number + 1)),
                ("all", &all),
                ("name", &playlist.title),
            ],
        );
        said.set(fill(
            "{place}: reading from {service}",
            &[("place", &place), ("service", &source.name)],
        ));
        let listed = spawn_blocking({
            let (read, id) = (source.read.clone(), playlist.id.clone());
            move || read(&id)
        });
        let Ok(Ok(tracks)) = listed.await else {
            failed += 1;
            continue;
        };
        let songs = tracks.len();
        let found = matched(&online, tracks, |done| {
            said.set(fill(
                "{place}: {done} of {songs} songs",
                &[("place", &place), ("done", &done), ("songs", &songs)],
            ));
        });
        let Some((songs, gone)) = found.await else {
            return fill(
                "YouTube Music stopped answering searches. {made} of {all} imported; try the rest later.",
                &[("made", &made), ("all", &all)],
            );
        };
        missing += gone;
        let (online, service) = (online.clone(), source.name);
        let saved =
            spawn_blocking(move || playlist_of(&online, &playlist.title, songs, service).map(drop));
        match saved.await {
            Ok(Ok(())) => made += 1,
            _ => failed += 1,
        }
    }
    let there = match online.cookies() {
        Some(_) => "Imported {made} of {all} to YouTube Music.",
        None => "Imported {made} of {all} to your library.",
    };
    let mut end = fill(there, &[("made", &made), ("all", &all)]);
    if missing > 0 {
        end += &fill(" Songs not found: {missing}.", &[("missing", &missing)]);
    }
    if failed > 0 {
        end += &fill(" Playlists that failed: {failed}.", &[("failed", &failed)]);
    }
    end
}

#[component]
pub fn Importer(playlists: Arc<Vec<Item>>, source: Source, onclose: EventHandler<()>) -> Element {
    let runtime = use_runtime();
    let mut chosen = use_signal(HashSet::<String>::new);
    let account = runtime.online().cookies().is_some();
    let mut said = use_signal(move || match account {
        true => tr("They arrive as private playlists.").to_owned(),
        false => tr("They arrive as playlists on this computer.").to_owned(),
    });
    let mut busy = use_signal(|| false);
    let picked = chosen.read().len();
    let every = picked == playlists.len();
    let start = {
        let playlists = playlists.clone();
        move |_| {
            let wanted = playlists.iter().filter(|p| chosen.peek().contains(&p.id));
            let wanted: Vec<Item> = wanted.cloned().collect();
            let (online, source) = (runtime.online().clone(), source.clone());
            busy.set(true);
            // shortcut: leaving the page stops it; move it into the app's state if that bites.
            spawn(async move {
                let end = import(online, source, wanted, said).await;
                said.set(end);
                busy.set(false);
            });
        }
    };
    let ids: Vec<String> = playlists.iter().map(|p| p.id.clone()).collect();
    rsx! {
        section { class: "flex flex-col gap-3 px-(--body-gutter)", "aria-label": tr("Import playlists"),
            div { class: "flex flex-wrap items-center gap-2",
                button { class: BUTTON, disabled: busy() || picked == 0, onclick: start, {fill("Import {picked}", &[("picked", &picked)])} }
                button { class: BUTTON, disabled: busy(),
                    onclick: move |_| match every {
                        true => chosen.write().clear(),
                        false => chosen.write().extend(ids.clone()),
                    },
                    if every { {tr("Clear")} } else { {tr("Select All")} }
                }
                button { class: BUTTON, disabled: busy(), onclick: move |_| onclose.call(()), {tr("Done")} }
            }
            p { role: "status", class: "type-callout text-secondary",
                "{said}"
                if busy() { {tr(" Stay on this page until it finishes.")} }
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
