//! Home's "Picked for you" cards.

use std::sync::Arc;

use ciel_core::{
    model::{Shelf, Track},
    picks::{self, Pick, PickKind},
    player::SourceKind,
};
use ciel_runtime::{Runtime, online::Online};
use dioxus::prelude::*;

use crate::i18n::{fill, tr};
use crate::{
    actions,
    load::{Load, use_page},
    look::Looks,
    nav::{Route, use_nav},
    state::{Heard, use_runtime},
    ui::{
        mood_art,
        moods::{self, Brand, MoodArt},
        motion::{Moving, Of},
        shelf::{SECTION, ShelfArrows, ShelfTitle},
        toast::use_toasts,
    },
};

const COLLAGE: [[&str; 2]; 6] = [
    ["#8F3F00", "#FF6A0F"],
    ["#2D8A20", "#4FD22C"],
    ["#173E9E", "#2F7BFF"],
    ["#4A1E99", "#8A4BFF"],
    ["#0B6E6E", "#14B8A6"],
    ["#8E1426", "#F0364F"],
];

/// The artists the welcome screen was told about, a different one first each time.
fn chosen(online: &Online) -> Vec<String> {
    let saved = online.store().settings.get("seedArtists").cloned();
    let mut ids: Vec<String> = saved
        .iter()
        .filter_map(|saved| saved.as_array())
        .flatten()
        .filter_map(|artist| artist["browseId"].as_str().map(str::to_owned))
        .collect();
    fastrand::shuffle(&mut ids);
    ids
}

#[component]
pub fn PickedForYou(shelves: Arc<Vec<Shelf>>, history: Arc<Vec<Track>>) -> Element {
    let heard = use_context::<Heard>();
    let mood = moods::suggested(heard)[0];
    let key = format!(
        "picks:{}:{}",
        history.first().map_or("", |t| &t.video_id),
        shelves.len()
    );
    let (from, played) = (shelves.clone(), history.clone());
    let (artists, _) = use_page(key, move |online| {
        let youtube = online.youtube()?;
        let ids = picks::artists(&played, &chosen(online), &from);
        // Load all at once; one after another would slow Home.
        anyhow::Ok(std::thread::scope(|scope| {
            let asked: Vec<_> = ids
                .iter()
                .map(|id| scope.spawn(|| youtube.artist(id).ok()))
                .collect();
            asked
                .into_iter()
                .filter_map(|ask| ask.join().ok().flatten())
                .collect::<Vec<_>>()
        }))
    });
    let artists = match artists {
        Load::Ready(artists) => artists,
        Load::Waiting | Load::Failed(_) => Default::default(),
    };
    let cards = picks::build(&shelves, &history, &artists, mood);
    if cards.is_empty() {
        return rsx! {};
    }
    rsx! {
        section { class: SECTION, "aria-label": tr("Picked for you"),
            ShelfTitle { title: tr("Picked for you") }
            div { class: "group/shelf relative", "data-shelf-row": "true",
                ul { class: "live-pick-list",
                    for (place, pick) in cards.into_iter().enumerate() {
                        li { key: "{place}-{pick.title}",
                            PickCard { pick: Shown(pick), first: place == 0 }
                        }
                    }
                }
                ShelfArrows {}
            }
        }
    }
}

/// A card as component input: equal when they look the same.
#[derive(Clone)]
struct Shown(Pick);

impl PartialEq for Shown {
    fn eq(&self, other: &Self) -> bool {
        let (a, b) = (&self.0, &other.0);
        a.title == b.title && a.eyebrow == b.eyebrow && a.image == b.image && a.id == b.id
    }
}

fn kind_name(kind: PickKind) -> &'static str {
    match kind {
        PickKind::Release => "release",
        PickKind::Personal => "personal",
        PickKind::Mood => "mood",
        PickKind::Similar => "similar",
        PickKind::Artist => "artist",
        PickKind::Mix => "mix",
        PickKind::Discovery => "discovery",
    }
}

async fn play(runtime: Arc<Runtime>, pick: Pick) -> Result<(), String> {
    let request = moods::ask();
    let online = runtime.online().clone();
    let asked = pick.clone();
    let got = tokio::task::spawn_blocking(move || picks::tracks(&online.youtube()?, &asked)).await;
    if !moods::still_asked(request) {
        return Ok(());
    }
    let Ok(Ok(tracks)) = got else {
        return Err(fill("Couldn’t load {name}", &[("name", &pick.title)]));
    };
    let kind = match pick.kind {
        PickKind::Artist => SourceKind::Artist,
        _ => SourceKind::Radio,
    };
    let id = pick.mood.map(|mood| mood.id).or(pick.id.as_deref());
    runtime.play_list(tracks, 0, actions::source(&pick.title, kind, id));
    Ok(())
}

#[component]
fn PickCard(pick: Shown, first: bool) -> Element {
    let Shown(pick) = pick;
    let runtime = use_runtime();
    let nav = use_nav();
    let toasts = use_toasts();
    let Looks(looks) = use_context();
    let mut loading = use_signal(|| false);
    let moving = !looks.read().reduce_motion;
    let kind = kind_name(pick.kind);
    let branded = matches!(
        pick.kind,
        PickKind::Personal | PickKind::Discovery | PickKind::Mood | PickKind::Similar
    );
    let photo = matches!(
        pick.kind,
        PickKind::Release | PickKind::Artist | PickKind::Mix
    );
    let station = matches!(pick.kind, PickKind::Personal | PickKind::Discovery)
        .then(|| mood_art::station(pick.kind == PickKind::Discovery, moving));
    let color = pick.mood.map(moods::eyebrow).unwrap_or_default();
    let asked = pick.clone();
    rsx! {
        button {
            r#type: "button",
            class: "live-pick-card live-pick-{kind}",
            "data-motion": if moving { "on" } else { "off" },
            "aria-busy": "{loading}",
            onclick: move |_| {
                let (runtime, pick) = (runtime.clone(), asked.clone());
                async move {
                    if let (PickKind::Release, Some(id)) = (pick.kind, &pick.id) {
                        nav.go(Route::Album(id.clone()));
                        return;
                    }
                    if loading() {
                        return;
                    }
                    loading.set(true);
                    if let Err(problem) = play(runtime, pick).await {
                        toasts.say(problem);
                    }
                    loading.set(false);
                }
            },
            if let Some(mood) = pick.mood {
                MoodArt { id: mood.id, portrait: true }
            }
            if let Some(shapes) = station {
                svg {
                    class: "live-station-art",
                    view_box: "0 0 100 140",
                    preserve_aspect_ratio: "none",
                    "aria-hidden": "true",
                    dangerous_inner_html: "{shapes}",
                }
            }
            if pick.kind == PickKind::Similar {
                Collage {
                    pictures: std::iter::once(pick.image.clone()).flatten().chain(pick.collage.clone()).collect::<Vec<_>>(),
                    name: pick.artist.clone(),
                }
            }
            if photo {
                span { class: "live-pick-photo",
                    if let Some(picture) = pick.image.clone() {
                        img {
                            class: "live-photo-blur",
                            src: "{ciel_core::pictures::sized(&picture, 60)}",
                            alt: "",
                            draggable: "false",
                            referrerpolicy: "no-referrer",
                        }
                        img {
                            class: "live-photo-cover",
                            src: "{ciel_core::pictures::sized(&picture, 560)}",
                            alt: "",
                            draggable: "false",
                            referrerpolicy: "no-referrer",
                        }
                    }
                    // shortcut: version 2 updated whichever card was scrolled to; here
                    // the release card updates.
                    if first && pick.kind == PickKind::Release {
                        Moving {
                            key: "{pick.title}",
                            of: Of::Album { title: pick.title.clone(), artists: pick.artist.clone() },
                            class: "live-photo-motion",
                        }
                    }
                }
            }
            if branded {
                Brand {}
            }
            span { class: "live-pick-caption",
                span { class: "live-pick-eyebrow", style: "color:{color}", "{pick.eyebrow}" }
                span { class: "live-pick-title",
                    if loading() {
                        {tr("Starting…")}
                    } else {
                        "{pick.title}"
                    }
                }
                if !pick.subtitle.is_empty() {
                    span { class: "live-pick-subtitle", "{pick.subtitle}" }
                }
            }
        }
    }
}

/// Up to three portraits in circles, on a colour the artist's name picks.
#[component]
fn Collage(pictures: Vec<String>, name: String) -> Element {
    // The same name hash as the web app, so each artist keeps their colour.
    let hash = name.chars().fold(0_i32, |n, c| {
        let first = c.encode_utf16(&mut [0; 2])[0];
        n.wrapping_mul(31).wrapping_add(i32::from(first))
    });
    let [from, to] = COLLAGE[hash.unsigned_abs() as usize % COLLAGE.len()];
    let slots: &[[u8; 3]] = match pictures.len() {
        1 => &[[50, 34, 66]],
        2 => &[[40, 28, 60], [72, 52, 36]],
        _ => &[[37, 26, 59], [76, 48, 33], [46, 61, 29]],
    };
    let places: Vec<(String, [u8; 3])> = pictures.into_iter().zip(slots.iter().copied()).collect();
    rsx! {
        span { class: "live-artist-collage", style: "background:linear-gradient({from}, {to})",
            for (place, (picture, [x, y, size])) in places.into_iter().enumerate() {
                img {
                    key: "{place}",
                    src: "{ciel_core::pictures::sized(&picture, 452)}",
                    alt: "",
                    draggable: "false",
                    referrerpolicy: "no-referrer",
                    style: "left:{x}%;top:{y}%;width:{size}%",
                }
            }
        }
    }
}
