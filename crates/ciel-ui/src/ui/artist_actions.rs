//! An artist's More menu, and the Download and Follow buttons beside Play.

use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use ciel_core::{
    links::{self, Preview},
    model::{ArtistPage, Item, Track},
    replay::thousands,
};
use ciel_runtime::{Runtime, own_library};
use dioxus::{core::spawn_forever, prelude::*};

use crate::i18n::{fill, tr};
use crate::{
    actions,
    icons::Icon,
    state::use_runtime,
    ui::{
        dialog::{Dialog, DialogButton},
        downloading::{self, Downloading},
        header::OVERLAY_BUTTON,
        popover::{MenuItem, MenuSeparator, Popover, QueueItems},
        toast::{Toasts, use_toasts},
    },
};

#[component]
pub fn ArtistActions(
    page: ReadSignal<Arc<ArtistPage>>,
    /// What a shared link shows.
    artwork: Option<String>,
    #[props(into)] class: String,
) -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let mut open = use_signal(|| false);
    let page_now = page();
    let empty = page_now.top_songs.is_empty();
    let add = use_callback(move |next: bool| {
        runtime.add(page.peek().top_songs.clone(), next);
        toasts.say(if next {
            tr("Playing next")
        } else {
            tr("Added to queue")
        });
        open.set(false);
    });
    rsx! {
        div { class,
            button {
                r#type: "button",
                class: OVERLAY_BUTTON,
                "aria-label": tr("Artist options"),
                title: tr("More"),
                "aria-haspopup": "menu",
                "aria-expanded": "{open}",
                onclick: move |_| open.toggle(),
                Icon { name: "Ellipsis", size: 19 }
            }
            if open() {
                Popover { place: "below-end", label: tr("Artist options"), onclose: move |()| open.set(false),
                    QueueItems { disabled: empty, onadd: add }
                    MenuSeparator {}
                    MenuItem {
                        symbol: "SquareAndArrowUp",
                        onselect: move |()| {
                            let page = page.peek();
                            let about = Preview {
                                title: &page.name,
                                by: "",
                                art: artwork.as_deref().unwrap_or_default(),
                                album: "",
                            };
                            if let Some(link) = links::share("artist", &page.id, about) {
                                actions::copy_text(&link);
                                toasts.say(tr("Link copied"));
                            }
                            open.set(false);
                        },
                        {tr("Share")}
                    }
                }
            }
        }
    }
}

/// The round buttons either side of Play.
const BESIDE_PLAY: &str = "grid size-11 flex-none place-items-center rounded-full border-[0.75px] border-quaternary bg-quinary text-primary enabled:hover:bg-quaternary";

#[component]
pub fn DownloadButton(page: ReadSignal<Arc<ArtistPage>>) -> Element {
    let catalog = Catalog::use_new(page);
    let looking = (catalog.looking)();
    let asked = catalog.asked.read().as_ref().map(Vec::len);
    let Downloading(queue) = use_context();
    let page_now = page();
    let collection = collection(&page_now.id);
    let downloading = queue.read().batches.iter().any(|one| one.id == collection);
    let label = match (downloading, looking) {
        (true, _) => tr("Cancel download"),
        (false, true) => tr("Cancel catalogue lookup"),
        (false, false) => tr("Download"),
    };
    let glyph = if downloading || looking {
        "Xmark"
    } else {
        "ArrowDown"
    };
    rsx! {
        button {
            r#type: "button",
            class: BESIDE_PLAY,
            "aria-label": "{label}",
            title: "{label}",
            onclick: move |_| catalog.press(),
            Icon { name: glyph, size: 20 }
        }
        if let Some(count) = asked {
            Dialog {
                title: tr("Download artist catalogue?"),
                description: fill("Download {count} songs by {name}?", &[("count", &thousands(count as u64)), ("name", &page_now.name)]),
                onclose: move |()| catalog.answer(false),
                actions: rsx! {
                    DialogButton { onclick: move |()| catalog.answer(false), {tr("Cancel")} }
                    DialogButton { primary: true, focused: true, onclick: move |()| catalog.answer(true), {tr("Download")} }
                },
            }
        }
    }
}

/// Catalogues bigger than this are asked about first.
const ASK_OVER: usize = 200;

fn collection(artist: &str) -> String {
    format!("artist:{artist}")
}

/// Downloading everything an artist has released.
#[derive(Clone, Copy)]
struct Catalog {
    /// Reading the release list, before saving any songs.
    looking: Signal<bool>,
    /// Songs waiting for a yes.
    asked: Signal<Option<Vec<Track>>>,
    start: Callback<Vec<Track>>,
    press: Callback<()>,
}

impl Catalog {
    fn use_new(page: ReadSignal<Arc<ArtistPage>>) -> Self {
        let runtime = use_runtime();
        let toasts = use_toasts();
        let mut looking = use_signal(|| false);
        let mut asked = use_signal(|| None::<Vec<Track>>);
        // Which lookup is current: leaving the page or cancelling ignores older ones.
        let wanted = use_hook(|| Arc::new(AtomicU64::new(0)));
        use_drop({
            let wanted = wanted.clone();
            move || {
                wanted.fetch_add(1, Ordering::Relaxed);
            }
        });
        let start = use_callback({
            let runtime = runtime.clone();
            move |tracks: Vec<Track>| {
                let page = page.peek().clone();
                if tracks.is_empty() {
                    return toasts.say(tr("No playable songs found for this artist"));
                }
                let (id, name) = (collection(&page.id), page.name.clone());
                downloading::album(runtime.clone(), id, name, tracks, toasts);
            }
        });
        let press = use_callback(move |()| {
            let page = page.peek().clone();
            let id = collection(&page.id);
            let queue = runtime.downloading();
            if queue.queue().batches.iter().any(|one| one.id == id) {
                return queue.cancel_album(&id);
            }
            let mine = wanted.fetch_add(1, Ordering::Relaxed) + 1;
            if *looking.peek() {
                return looking.set(false);
            }
            looking.set(true);
            toasts.say(fill("Loading {name}’s catalogue…", &[("name", &page.name)]));
            let (runtime, wanted) = (runtime.clone(), wanted.clone());
            spawn(async move {
                let still = wanted.clone();
                let found = tokio::task::spawn_blocking(move || {
                    let going = || still.load(Ordering::Relaxed) == mine;
                    runtime.online().youtube()?.artist_catalog(&page, going)
                })
                .await;
                if wanted.load(Ordering::Relaxed) != mine {
                    return;
                }
                looking.set(false);
                match found {
                    Ok(Ok(tracks)) if tracks.len() > ASK_OVER => asked.set(Some(tracks)),
                    Ok(Ok(tracks)) => start.call(tracks),
                    Ok(Err(problem)) => toasts.say(problem.to_string()),
                    Err(_) => toasts.say(tr("Couldn’t load the artist catalogue")),
                }
            });
        });
        Self {
            looking,
            asked,
            start,
            press,
        }
    }

    fn press(self) {
        self.press.call(());
    }

    fn answer(mut self, yes: bool) {
        let tracks = self.asked.write().take();
        if let Some(tracks) = tracks.filter(|_| yes) {
            self.start.call(tracks);
        }
    }
}

/// Follows on YouTube Music when signed in, and always in the library on this computer.
pub fn follow(runtime: &Runtime, artist: Item, followed: bool, toasts: Toasts) {
    let account = runtime.online().cookies().is_some();
    let id = artist.id.clone();
    own_library::set_followed(runtime.online(), artist, followed);
    if account {
        let online = runtime.online().clone();
        // Keeps running even if the welcome screen closes first.
        spawn_forever(async move {
            let done =
                tokio::task::spawn_blocking(move || online.youtube()?.set_followed(&id, followed));
            if !matches!(done.await, Ok(Ok(()))) {
                toasts.say(tr("YouTube Music didn’t take the follow"));
            }
        });
    }
}

/// Follow, or a tick once the artist is followed.
#[component]
pub fn FollowButton(artist: Item, subscribed: bool) -> Element {
    let runtime = use_runtime();
    let toasts = use_toasts();
    let account = runtime.online().cookies().is_some();
    let mut on = use_signal({
        let (runtime, id) = (runtime.clone(), artist.id.clone());
        move || {
            let kept = own_library::read(runtime.online()).followed;
            kept.iter().any(|one| one.id == id) || (account && subscribed)
        }
    });
    let glyph = if on() { "Checkmark" } else { "Plus" };
    let label = if on() { tr("Following") } else { tr("Follow") };
    rsx! {
        button {
            r#type: "button",
            "aria-pressed": "{on}",
            class: BESIDE_PLAY,
            "aria-label": "{label}",
            title: "{label}",
            onclick: move |_| {
                let followed = !on();
                on.set(followed);
                follow(&runtime, artist.clone(), followed, toasts);
            },
            Icon { name: glyph, size: 20 }
        }
    }
}
