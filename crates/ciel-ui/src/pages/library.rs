//! Library pages.

use std::sync::Arc;

use ciel_core::{
    model::{BrowsePage, Item, Kind, Layout, Track},
    player::SourceKind,
    replay::Period,
    youtube::Library as Part,
};
use ciel_runtime::{files, own_library};
use dioxus::prelude::*;

use crate::i18n::tr;
use crate::{
    actions,
    icons::Icon,
    load::{Load, use_page},
    nav::{Route, use_nav},
    pages::{
        Header,
        browse::{Parts, listing},
        settings::brand::{Brand, Mark},
    },
    spotify,
    state::use_runtime,
    ui::{
        cards::Card,
        dialog::{Dialog, DialogButton, FIELD},
        replay_cards::ReplayCards,
        states::Empty,
    },
};

const LINKS: [(&str, &str); 9] = [
    ("Liked Songs", "HeartFill"),
    ("Playlists", "MusicNoteList"),
    ("Albums", "Opticaldisc"),
    ("Artists", "Person2"),
    ("Songs", "MusicNote"),
    ("Recently Played", "Clock"),
    ("Downloads", "ArrowDownCircle"),
    ("Local Music", "Folder"),
    ("Playlist Studio", "Sparkles"),
];

fn route(title: &str, signed_in: bool) -> Route {
    match title {
        // YouTube Music's own list of what you liked; signed out, this computer's.
        "Liked Songs" if signed_in => Route::Playlist("VLLM".to_owned()),
        "Liked Songs" => Route::Section(Part::Songs),
        "Playlists" => Route::Section(Part::Playlists),
        "Albums" => Route::Section(Part::Albums),
        "Artists" => Route::Section(Part::Artists),
        "Songs" => Route::Section(Part::Songs),
        "Recently Played" => Route::Section(Part::Recent),
        "Downloads" => Route::Downloads,
        "Playlist Studio" => Route::Studio,
        "Local Music" => Route::LocalMusic,
        _ => Route::Spotify,
    }
}

const HEADING: &str = "mb-4 type-header-emphasized";

#[component]
pub fn Library() -> Element {
    let runtime = use_runtime();
    let nav = use_nav();
    let heard = runtime.replay().summary(Period::All).total_ms > 0;
    let spotify = spotify::signed_in(&runtime);
    let signed_in = runtime.online().cookies().is_some();
    let kept = match signed_in {
        true => Vec::new(),
        false => {
            let own = own_library::read(runtime.online());
            own.saved.into_iter().chain(own.followed).take(12).collect()
        }
    };
    let empty = kept.is_empty();
    // Signed out, "Songs" would be the liked ones again.
    let rows = LINKS
        .into_iter()
        .filter(move |(title, _)| signed_in || *title != "Songs");
    let spotify_detail = match spotify {
        true => tr("Your playlists, and import to YouTube Music"),
        false => tr("Sign in to bring your playlists in"),
    };
    rsx! {
        Header { title: tr("Library") }
        div { class: "mx-(--body-gutter) mt-5",
            if heard {
                section { class: "mb-6",
                    div { class: "mb-3", h2 { class: "type-header-emphasized", {tr("Your Replay")} } }
                    ReplayCards { period: Period::All }
                }
            }
            nav { "aria-label": tr("Library sections"), class: "ciel-library-sections",
                for (title, icon) in rows {
                    Row {
                        key: "{title}",
                        title: tr(title),
                        icon,
                        onclick: move |()| nav.go(route(title, signed_in)),
                    }
                }
                // Always here, as on the phone.
                Row {
                    title: tr("Spotify"),
                    detail: spotify_detail,
                    brand: Brand::Spotify,
                    onclick: move |()| nav.go(Route::Spotify),
                }
                if signed_in {
                    NewPlaylist {}
                }
            }
            if signed_in {
                RecentlyAdded {}
            } else {
                Added { items: kept }
            }
            OnDevice {}
            if !signed_in && empty {
                p { class: "mt-6 text-secondary",
                    {tr("Like, save and follow to fill your library. Downloads are always here.")}
                }
            }
        }
    }
}

#[component]
pub fn Row(
    title: &'static str,
    #[props(default)] detail: &'static str,
    #[props(default)] icon: &'static str,
    /// A service's own logo, in place of the icon.
    brand: Option<Brand>,
    onclick: EventHandler<()>,
) -> Element {
    rsx! {
        a {
            class: "ciel-library-row flex cursor-pointer items-center gap-3 px-4 py-3.5 text-primary",
            tabindex: "0",
            onclick: move |_| onclick.call(()),
            if let Some(brand) = brand {
                Mark { brand, size: 23 }
            } else {
                Icon { name: icon, size: 23, class: "text-secondary" }
            }
            span { class: "min-w-0 flex-1",
                span { class: "block type-body", "{title}" }
                if !detail.is_empty() {
                    span { class: "block type-callout text-secondary", "{detail}" }
                }
            }
            Icon { name: "ChevronRight", size: 17, class: "text-secondary" }
        }
    }
}

/// Makes a private YouTube Music playlist and opens it.
#[component]
fn NewPlaylist() -> Element {
    let runtime = use_runtime();
    let nav = use_nav();
    let mut open = use_signal(|| false);
    let mut name = use_signal(String::new);
    let mut busy = use_signal(|| false);
    let mut problem = use_signal(String::new);
    let create = use_callback(move |()| {
        let title = name.peek().trim().to_owned();
        if title.is_empty() || *busy.peek() {
            return;
        }
        busy.set(true);
        let online = runtime.online().clone();
        spawn(async move {
            let made = tokio::task::spawn_blocking(move || {
                online.youtube()?.create_playlist(&title, "", &[])
            });
            let made = made.await;
            busy.set(false);
            match made {
                Ok(Ok(id)) => {
                    open.set(false);
                    name.set(String::new());
                    nav.go(Route::Playlist(format!("VL{id}")));
                }
                Ok(Err(e)) => problem.set(format!("{e:#}")),
                Err(e) => problem.set(e.to_string()),
            }
        });
    });
    rsx! {
        Row { title: tr("New Playlist"), icon: "Plus", onclick: move |()| open.set(true) }
        if open() {
            Dialog {
                title: tr("New playlist"),
                description: if problem().is_empty() { tr("Saved to YouTube Music, private.").to_owned() } else { problem() },
                onclose: move |()| open.set(false),
                actions: rsx! {
                    DialogButton { onclick: move |()| open.set(false), {tr("Cancel")} }
                    DialogButton {
                        primary: true,
                        disabled: busy() || name().trim().is_empty(),
                        onclick: move |()| create.call(()),
                        {tr("Create")}
                    }
                },
                input {
                    class: FIELD,
                    placeholder: tr("Playlist name"),
                    value: "{name}",
                    oninput: move |event| name.set(event.value()),
                    onkeydown: move |event| {
                        if event.key() == Key::Named(NamedKey::Enter) {
                            create.call(());
                        }
                    },
                }
            }
        }
    }
}

/// Alternate playlists and albums, newest first.
#[component]
fn RecentlyAdded() -> Element {
    let grid = |part: Part| {
        use_page(format!("library {}", part.title()), move |online| {
            let got = online.youtube()?.library(part)?;
            Ok((Arc::new(got.data), got.next))
        })
        .0
    };
    let (playlists, albums) = (grid(Part::Playlists), grid(Part::Albums));
    let items = |page: &Load<(Arc<BrowsePage>, Option<String>)>| match page {
        Load::Ready(part) => part.0.grid.clone(),
        _ => Vec::new(),
    };
    let (playlists, albums) = (items(&playlists), items(&albums));
    let recent: Vec<_> = (0..playlists.len().max(albums.len()))
        .flat_map(|at| [playlists.get(at), albums.get(at)])
        .flatten()
        .take(12)
        .cloned()
        .collect();
    rsx! { Added { items: recent } }
}

#[component]
fn Added(items: Vec<Item>) -> Element {
    if items.is_empty() {
        return rsx! {};
    }
    rsx! {
        section { class: "mt-8",
            h2 { class: HEADING, {tr("Recently Added")} }
            ul { class: "grid grid-cols-2 gap-x-4 gap-y-6 sm:grid-cols-3 lg:grid-cols-4 xl:grid-cols-6",
                for (place, item) in items.into_iter().enumerate() {
                    li { key: "{place}-{item.id}",
                        Card {
                            layout: if item.kind == Kind::Artist { Layout::Circle } else { Layout::Square },
                            item,
                        }
                    }
                }
            }
        }
    }
}

/// What is on this computer: local folders first, then downloads.
#[component]
fn OnDevice() -> Element {
    let runtime = use_runtime();
    let found = use_resource({
        let runtime = runtime.clone();
        move || {
            let folders = files::folders(runtime.online());
            let downloads = runtime.downloads().cloned();
            async move {
                let read = tokio::task::spawn_blocking(move || {
                    let mut found = files::local_music(&folders);
                    found.extend(downloads.map(|d| files::downloaded(&d)).unwrap_or_default());
                    found
                        .into_iter()
                        .map(|one| one.track)
                        .collect::<Vec<Track>>()
                });
                read.await.unwrap_or_default()
            }
        }
    });
    let tracks = found().unwrap_or_default();
    if tracks.is_empty() {
        return rsx! {};
    }
    rsx! {
        section { class: "mt-8 pb-8",
            h2 { class: HEADING, {tr("On Device")} }
            ul { class: "grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-4 xl:grid-cols-6",
                for (place, track) in tracks.iter().take(12).cloned().enumerate() {
                    li { key: "{place}-{track.video_id}",
                        button {
                            class: "w-full rounded-xl bg-quinary p-3 text-left",
                            onclick: {
                                let (runtime, tracks) = (runtime.clone(), tracks.clone());
                                move |_| {
                                    let from = actions::source(tr("On Device"), SourceKind::Library, None);
                                    runtime.play_list(tracks.clone(), place, from);
                                }
                            },
                            span { class: "mb-2 grid aspect-square place-items-center rounded-lg bg-white/5",
                                Icon { name: "MusicNote", size: 28 }
                            }
                            span { class: "block truncate", "{track.title}" }
                            span { class: "block truncate text-secondary", {track.artist_line()} }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn Section(section: Part) -> Element {
    let runtime = use_runtime();
    if runtime.online().cookies().is_some() {
        return rsx! { Signed { section } };
    }
    // Signed out: what was liked, saved and followed on this computer.
    let own = own_library::read(runtime.online());
    let saved = |kind: Kind| {
        own.saved
            .iter()
            .filter(|i| i.kind == kind)
            .cloned()
            .collect()
    };
    let (grid, tracks) = match section {
        Part::Artists => (own.followed.clone(), Vec::new()),
        Part::Albums => (saved(Kind::Album), Vec::new()),
        Part::Playlists => (saved(Kind::Playlist), Vec::new()),
        Part::Songs => (Vec::new(), own.liked.clone()),
        _ => {
            return rsx! {
                Header { title: section.title(), back: true }
                Empty {
                    title: tr("Sign in to see your library"),
                    detail: tr("Your playlists, albums, artists and songs are kept by YouTube Music."),
                }
            };
        }
    };
    // Signed out, the songs here are the ones liked on this computer.
    let title = match section {
        Part::Songs => tr("Liked Songs"),
        _ => section.title(),
    };
    if grid.is_empty() && tracks.is_empty() {
        return rsx! {
            Header { title, back: true }
            Empty {
                title: tr("Nothing here yet"),
                detail: tr("Songs you like and things you save or follow show here."),
            }
        };
    }
    let page = BrowsePage {
        grid,
        tracks,
        ..BrowsePage::default()
    };
    rsx! { Parts { title, first: Arc::new(page), next: None::<String> } }
}

#[component]
fn Signed(section: Part) -> Element {
    let title = section.title();
    let fetch = use_page(format!("library {title}"), move |online| {
        let part = online.youtube()?.library(section)?;
        Ok((Arc::new(part.data), part.next))
    });
    listing(title.to_owned(), fetch)
}
