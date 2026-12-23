//! Downloads in progress, as every view shows them: starting them and the menu rows.

use std::{path::PathBuf, sync::Arc, time::Duration};

use ciel_core::model::Track;
use ciel_runtime::files;
use ciel_runtime::{
    Runtime,
    downloading::{Done, Queue},
    player::local,
};
use dioxus::{core::spawn_forever, prelude::*};

use super::{
    popover::MenuItem,
    toast::{Toasts, use_toasts},
};
use crate::i18n::{fill, tr};
use crate::{
    icons::Icon,
    spotify::Spotify,
    state::{SavedChanged, use_runtime},
};

/// How often the queue is read.
const LOOK: Duration = Duration::from_millis(250);
/// How long the menu stays on a finished download.
const SEEN: Duration = Duration::from_millis(850);

#[derive(Clone, Copy)]
pub struct Downloading(pub Signal<Queue>);

/// Keeps the queue's copy for the window, and tells the lists when a song arrives.
pub fn use_downloading() {
    let runtime = use_runtime();
    let mut queue = use_context_provider(|| Downloading(Signal::new(Queue::default()))).0;
    let mut changed = use_context::<SavedChanged>().0;
    use_future(move || {
        let runtime = runtime.clone();
        async move {
            loop {
                tokio::time::sleep(LOOK).await;
                let now = runtime.downloading().queue();
                if *queue.peek() != now {
                    if queue.peek().saved != now.saved {
                        *changed.write() += 1;
                    }
                    queue.set(now);
                }
            }
        }
    });
}

/// The song's file in Ciel's own downloads, if it has one.
pub fn downloaded(runtime: &Runtime, id: &str) -> Option<PathBuf> {
    let path = local::place(id)?;
    runtime.downloads()?.holds(&path).then_some(path)
}

/// Whether there is somewhere to download the song from: YouTube, or an add-on.
pub fn savable(id: &str) -> bool {
    local::is_youtube(id) || ciel_core::addons::parts(id).is_some()
}

/// Fetches Spotify Canvas clips for downloads that have no moving cover yet.
fn keep_canvases(runtime: &Runtime, spotify: Option<&Spotify>, tracks: &[Track]) {
    let (Some(spotify), Some(downloads)) = (spotify, runtime.downloads()) else {
        return;
    };
    for track in tracks {
        if let Some(path) = downloaded(runtime, &track.video_id) {
            files::keep_clip(runtime.online(), downloads, track, &path, |track| {
                spotify.clip(runtime, track)
            });
        }
    }
}

/// Downloads one song, saying how it went.
pub fn song(runtime: Arc<Runtime>, track: Track, toasts: Toasts) {
    let Some(downloads) = runtime.downloads().cloned() else {
        return toasts.say(tr("There is no library folder to download into."));
    };
    toasts.say(fill("Downloading “{title}”…", &[("title", &track.title)]));
    let spotify = try_consume_context::<Spotify>();
    spawn_forever(async move {
        let title = track.title.clone();
        let done = tokio::task::spawn_blocking(move || {
            let queue = runtime.downloading();
            let done = queue.song(runtime.online(), runtime.covers(), &downloads, &track);
            if matches!(done, Done::Saved(_)) {
                let (runtime, one) = (runtime.clone(), [track]);
                std::thread::spawn(move || keep_canvases(&runtime, spotify.as_ref(), &one));
            }
            done
        });
        match done.await {
            Ok(Done::Saved(path)) => {
                toasts.offer(
                    fill("Downloaded “{title}”", &[("title", &title)]),
                    tr("Show"),
                    move || {
                        if let Err(problem) = ciel_platform::open::reveal(&path) {
                            eprintln!("showing a download: {problem}");
                        }
                    },
                );
            }
            Ok(Done::Busy) => toasts.say(tr("Already downloading")),
            Ok(Done::Stopped) => {}
            Ok(Done::Failed) | Err(_) => toasts.say(tr("Couldn’t download this song")),
        }
    });
}

/// Downloads the songs of a list that aren't here yet.
pub fn album(runtime: Arc<Runtime>, id: String, title: String, tracks: Vec<Track>, toasts: Toasts) {
    let Some(downloads) = runtime.downloads().cloned() else {
        return toasts.say(tr("There is no library folder to download into."));
    };
    let mut seen = std::collections::HashSet::new();
    let pending: Vec<Track> = tracks
        .into_iter()
        .filter(|track| savable(&track.video_id))
        .filter(|track| seen.insert(track.video_id.clone()))
        .filter(|track| downloaded(&runtime, &track.video_id).is_none())
        .collect();
    if pending.is_empty() {
        return toasts.say(fill(
            "“{title}” is already downloaded",
            &[("title", &title)],
        ));
    }
    let total = pending.len();
    let said = match total {
        1 => "Downloading “{title}” (1 song)…",
        _ => "Downloading “{title}” ({total} songs)…",
    };
    toasts.say(fill(said, &[("title", &title), ("total", &total)]));
    let spotify = try_consume_context::<Spotify>();
    spawn_forever(async move {
        let name = title.clone();
        let done = tokio::task::spawn_blocking(move || {
            let queue = runtime.downloading();
            let (online, covers) = (runtime.online(), runtime.covers());
            let saved = queue.album(online, covers, &downloads, &id, &name, &pending);
            let runtime = runtime.clone();
            std::thread::spawn(move || keep_canvases(&runtime, spotify.as_ref(), &pending));
            saved
        });
        toasts.say(match done.await {
            Ok(Some(saved)) if saved == total => fill("Downloaded “{title}”", &[("title", &title)]),
            Ok(Some(saved)) => fill(
                "Downloaded {saved} of {total} songs from “{title}”",
                &[("saved", &saved), ("total", &total), ("title", &title)],
            ),
            Ok(None) => fill("Cancelled download for “{title}”", &[("title", &title)]),
            Err(_) => fill("Couldn’t download “{title}”", &[("title", &title)]),
        });
    });
}

/// A spinning ring until data arrives.
#[component]
pub fn Ring(fraction: f64, size: u32, #[props(default)] stop: bool) -> Element {
    let around = 2.0 * std::f64::consts::PI * 7.0;
    let waiting = fraction <= 0.0;
    let shown = if waiting {
        0.28
    } else {
        fraction.clamp(0.04, 1.0)
    };
    let offset = around * (1.0 - shown);
    rsx! {
        svg { width: "{size}", height: "{size}", view_box: "0 0 20 20", fill: "none", "aria-hidden": "true",
            g { class: if waiting { "origin-center animate-spin" },
                circle { cx: "10", cy: "10", r: "7", stroke: "currentColor", "stroke-opacity": "0.22", "stroke-width": "2" }
                circle { cx: "10", cy: "10", r: "7", stroke: "currentColor", "stroke-width": "2", "stroke-linecap": "round", "stroke-dasharray": "{around}", "stroke-dashoffset": "{offset}", transform: "rotate(-90 10 10)" }
            }
            if stop {
                rect { x: "7.25", y: "7.25", width: "5.5", height: "5.5", rx: "1.1", fill: "currentColor" }
            }
        }
    }
}

/// The song menu's Download row, which stays open to show how far it got.
#[component]
pub fn Row(track: Track, onclose: EventHandler<()>) -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let Downloading(queue) = use_context();
    let changed = use_context::<SavedChanged>().0;
    let id = use_hook(|| track.video_id.clone());
    let coming = use_memo({
        let id = id.clone();
        move || {
            let queue = queue.read();
            let mut active = queue.active.iter();
            active
                .find(|one| one.track.video_id == id)
                .map(|one| one.fraction)
        }
    });
    let failed = queue.read().failed.iter().any(|one| one.video_id == id);
    let _saved = changed();
    let file = downloaded(&runtime, &id);
    // Closes a moment after the download it was watching finishes.
    let mut watched = use_signal(|| false);
    let done = file.is_some();
    use_effect(use_reactive!(|(done,)| {
        if coming().is_some() {
            watched.set(true);
        } else if done && *watched.peek() {
            watched.set(false);
            spawn(async move {
                tokio::time::sleep(SEEN).await;
                onclose.call(());
            });
        }
    }));
    let again = {
        let (runtime, track) = (runtime.clone(), track);
        move |()| song(runtime.clone(), track.clone(), toasts)
    };
    if let Some(fraction) = coming() {
        let percent = (fraction > 0.0).then(|| format!("{:.0}%", fraction * 100.0));
        return rsx! {
            MenuItem {
                lead: rsx! { span { class: "text-primary", Ring { fraction, size: 17 } } },
                trailing: percent.map(|percent| rsx! { span { class: "type-caption-1 font-semibold text-primary tabular-nums", "{percent}" } }),
                onselect: move |()| runtime.downloading().cancel(&id),
                {tr("Downloading")}
            }
        };
    }
    if failed {
        return rsx! {
            MenuItem {
                lead: rsx! { Icon { name: "ExclamationmarkCircle", size: 17, class: "text-red" } },
                trailing: rsx! { span { class: "type-caption-1 font-semibold text-red", {tr("Retry")} } },
                description: tr("Download failed"),
                onselect: again,
                {tr("Download failed")}
            }
        };
    }
    if let Some(path) = file {
        return rsx! {
            MenuItem {
                lead: rsx! { span { class: "text-primary", Icon { name: "CheckmarkCircle", size: 17 } } },
                trailing: rsx! { span { class: "type-caption-1 font-medium text-primary", {tr("Remove")} } },
                onselect: move |()| {
                    onclose.call(());
                    let said = tr("Removed download").to_owned();
                    crate::ui::menu::remove(runtime.clone(), vec![path.clone()], said, toasts, changed);
                },
                {tr("Downloaded")}
            }
        };
    }
    rsx! {
        MenuItem { symbol: "ArrowDownCircle", onselect: again, {tr("Download")} }
    }
}

/// The album menu's row: Download all, how far it got, or Remove.
#[component]
pub fn AlbumRow(
    id: String,
    title: String,
    tracks: Vec<Track>,
    onclose: EventHandler<()>,
) -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let Downloading(queue) = use_context();
    let changed = use_context::<SavedChanged>().0;
    let _saved = changed();
    let mut seen = std::collections::HashSet::new();
    let songs: Vec<Track> = tracks
        .into_iter()
        .filter(|track| savable(&track.video_id))
        .filter(|track| seen.insert(track.video_id.clone()))
        .collect();
    let files: Vec<PathBuf> = songs
        .iter()
        .filter_map(|track| downloaded(&runtime, &track.video_id))
        .collect();
    let (total, have) = (songs.len(), files.len());
    let all = total > 0 && have == total;
    let batch = {
        let queue = queue.read();
        let batch = queue.batches.iter().find(|one| one.id == id);
        batch.map(|batch| (batch.fraction(&queue.active), batch.completed, batch.total))
    };
    // Closes a moment after the download it was watching finishes.
    let mut watched = use_signal(|| false);
    let coming = batch.is_some();
    use_effect(use_reactive!(|(coming, all)| {
        if coming {
            watched.set(true);
        } else if all && *watched.peek() {
            watched.set(false);
            spawn(async move {
                tokio::time::sleep(SEEN).await;
                onclose.call(());
            });
        }
    }));
    if let Some((fraction, completed, total)) = batch {
        let percent = (fraction * 100.0).round();
        let cancel = match percent > 0.0 {
            true => fill("{percent}% · Cancel", &[("percent", &percent)]),
            false => tr("Cancel").to_owned(),
        };
        return rsx! {
            MenuItem {
                lead: rsx! { span { class: "text-primary", Ring { fraction, size: 17, stop: true } } },
                description: fill(if total == 1 { "{completed} of 1 song" } else { "{completed} of {total} songs" }, &[("completed", &completed), ("total", &total)]),
                trailing: rsx! { span { class: "type-caption-1 font-semibold text-primary tabular-nums", "{cancel}" } },
                onselect: move |()| runtime.downloading().cancel_album(&id),
                {tr("Downloading")}
            }
        };
    }
    if all {
        return rsx! {
            MenuItem {
                lead: rsx! { span { class: "text-primary", Icon { name: "CheckmarkCircle", size: 17 } } },
                trailing: rsx! { span { class: "type-caption-1 font-medium text-primary", {tr("Remove")} } },
                onselect: move |()| {
                    onclose.call(());
                    let said = fill("Removed downloads for “{title}”", &[("title", &title)]);
                    crate::ui::menu::remove(runtime.clone(), files.clone(), said, toasts, changed);
                },
                {tr("Downloaded")}
            }
        };
    }
    let left = match have {
        0 => String::new(),
        have => fill(
            "{left} of {total} remaining",
            &[("left", &(total - have)), ("total", &total)],
        ),
    };
    rsx! {
        MenuItem {
            symbol: "ArrowDownCircle",
            description: left,
            disabled: total == 0,
            onselect: move |()| {
                album(runtime.clone(), id.clone(), title.clone(), songs.clone(), toasts);
            },
            {tr("Download all")}
        }
    }
}
