//! Local Music: imported files are copied into Ciel's music folder, so removing one
//! leaves the original.

use std::path::{Path, PathBuf};

use ciel_core::player::{Source, SourceKind};
use ciel_runtime::{files, player::local::SOUND};
use dioxus::prelude::*;

use crate::i18n::{fill, tr};
use crate::{
    icons::Icon,
    state::use_runtime,
    ui::{art::TrackArt, header::PageHeader},
};

const BUTTON: &str = "inline-flex h-9 items-center justify-center gap-2 rounded-pill bg-pill-bg px-5 type-body-emphasized text-pill enabled:hover:opacity-90 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-key disabled:opacity-50";
const TRASH: &str = "grid size-11 flex-none place-items-center rounded-lg text-secondary transition-colors hover:bg-quinary hover:text-primary focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-key";

#[component]
pub fn LocalMusic() -> Element {
    let runtime = use_runtime();
    // The Ciel music folder, where the imported copies go.
    let root = runtime
        .downloads()
        .and_then(|d| d.songs.parent())
        .map(Path::to_owned);
    let mut changes = use_signal(|| 0);
    let mut busy = use_signal(|| false);
    let mut error = use_signal(String::new);
    let found = use_resource({
        let runtime = runtime.clone();
        move || {
            let _ = changes();
            let folders = files::folders(runtime.online());
            async move {
                let read = tokio::task::spawn_blocking(move || files::local_music(&folders));
                read.await.unwrap_or_default()
            }
        }
    });
    let songs = found.read().clone();
    let tracks: Vec<_> = songs.iter().flatten().map(|s| s.track.clone()).collect();
    let paths: Vec<_> = songs.iter().flatten().map(|s| s.path.clone()).collect();
    let _ = changes();
    // Folders added by an earlier build are read in place.
    let others: Vec<_> = files::folders(runtime.online())
        .into_iter()
        .filter(|folder| !root.as_deref().is_some_and(|r| files::is_import(r, folder)))
        .collect();
    let (importing, into) = (runtime.clone(), root.clone());
    let import = move |_| {
        let (runtime, Some(root)) = (importing.clone(), into.clone()) else {
            return;
        };
        spawn(async move {
            let chosen = rfd::AsyncFileDialog::new()
                .set_title(tr("Choose music"))
                .add_filter(tr("Music"), &SOUND)
                .pick_files()
                .await;
            let Some(chosen) = chosen else { return };
            let chosen: Vec<PathBuf> = chosen.iter().map(|f| f.path().to_owned()).collect();
            busy.set(true);
            error.set(String::new());
            let online = runtime.online().clone();
            let done = tokio::task::spawn_blocking(move || files::import(&online, &root, &chosen));
            if !matches!(done.await, Ok(Ok(()))) {
                error.set(
                    tr("Could not import all selected files. Check available storage.").into(),
                );
            }
            busy.set(false);
            changes += 1;
        });
    };
    rsx! {
        PageHeader { title: tr("Local Music"), back: true }
        div { class: "mx-(--body-gutter) mt-6 mb-10",
            button { r#type: "button", class: BUTTON, disabled: busy() || root.is_none(), onclick: import,
                Icon { name: "Folder", size: 18 }
                if busy() { {tr("Importing…")} } else { {tr("Import music")} }
            }
            if !error().is_empty() {
                p { role: "alert", class: "mt-3 text-secondary", "{error}" }
            }
            if songs.as_ref().is_some_and(Vec::is_empty) {
                p { class: "mt-6 text-secondary", {tr("Import audio files to play them from this device.")} }
            }
            ul { class: "mt-3",
                for folder in others {
                    li { key: "{folder.display()}", class: "flex items-center gap-3 px-3 text-secondary",
                        span { class: "min-w-0 flex-1 truncate type-callout", "{folder.display()}" }
                        button {
                            r#type: "button",
                            class: TRASH,
                            "aria-label": fill("Stop showing {display}", &[("display", &folder.display())]),
                            title: tr("Stop showing this folder"),
                            onclick: {
                                let (runtime, folder) = (runtime.clone(), folder);
                                move |_| {
                                    let mut listed = files::folders(runtime.online());
                                    listed.retain(|one| *one != folder);
                                    files::keep_folders(runtime.online(), &listed);
                                    changes += 1;
                                }
                            },
                            Icon { name: "Trash", size: 18 }
                        }
                    }
                }
            }
            ul { class: "mt-5",
                for (place, track) in tracks.clone().into_iter().enumerate() {
                    li { key: "{place}-{track.video_id}", class: "flex items-center gap-3 rounded-xl px-3 py-2 hover:bg-quinary",
                        button {
                            r#type: "button",
                            class: "grid size-11 flex-none place-items-center overflow-hidden rounded-lg bg-quinary",
                            "aria-label": fill("Play {title}", &[("title", &track.title)]),
                            onclick: {
                                let (runtime, tracks) = (runtime.clone(), tracks.clone());
                                move |_| runtime.play_list(tracks.clone(), place, source())
                            },
                            if track.thumbnail.is_some() {
                                TrackArt { id: track.video_id.clone(), thumbnail: track.thumbnail.clone(), width: 44, radius: "0px" }
                            } else {
                                Icon { name: "MusicNote", size: 20 }
                            }
                        }
                        button {
                            r#type: "button",
                            class: "min-w-0 flex-1 text-left",
                            onclick: {
                                let (runtime, tracks) = (runtime.clone(), tracks.clone());
                                move |_| runtime.play_list(tracks.clone(), place, source())
                            },
                            span { class: "block truncate", "{track.title}" }
                            span { class: "block truncate text-secondary", "{track.artist_line()}" }
                        }
                        if root.as_deref().is_some_and(|r| files::is_import(r, &paths[place])) {
                            button {
                                r#type: "button",
                                class: TRASH,
                                "aria-label": fill("Remove {title}", &[("title", &track.title)]),
                                onclick: {
                                    let path = paths[place].clone();
                                    move |_| remove(path.clone(), error, changes)
                                },
                                Icon { name: "Trash", size: 18 }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Deletes an imported copy, once that is confirmed.
fn remove(path: PathBuf, mut error: Signal<String>, mut changes: Signal<i32>) {
    spawn(async move {
        let answer = rfd::AsyncMessageDialog::new()
            .set_title("Ciel")
            .set_description(tr(
                "Remove this imported copy from Ciel? Your original file will stay on your device.",
            ))
            .set_buttons(rfd::MessageButtons::OkCancel)
            .show()
            .await;
        if answer != rfd::MessageDialogResult::Ok {
            return;
        }
        if let Err(problem) = std::fs::remove_file(&path) {
            eprintln!("local music: {problem}");
            error.set(tr("Could not remove the imported copy.").into());
        }
        changes += 1;
    });
}

fn source() -> Source {
    Source {
        title: tr("Local Music").to_owned(),
        kind: SourceKind::Other,
        id: None,
    }
}
