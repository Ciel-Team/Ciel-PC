//! Artist page: picture, name, Play and Follow, newest release beside top songs, shelves
//! and the description.

use std::sync::Arc;

use ciel_core::{
    model::{ArtistPage, Item, Kind},
    player::SourceKind,
};
use dioxus::prelude::*;

use crate::i18n::{fill, tr};
use crate::{
    actions,
    icons::Icon,
    load::{Load, use_page},
    nav::Route,
    state::use_runtime,
    ui::{
        artist_actions::{ArtistActions, DownloadButton, FollowButton},
        header::BackButton,
        latest::{Latest, latest_release},
        motion::use_artist_art,
        shelf::ShelfRow,
        signature::{AboutSignature, HeaderSignature, Shown, use_signature},
        states::{Failed, Loading},
        tint::{Tint, use_artist_icon, use_artwork_color, use_page_tint},
    },
};

#[component]
pub fn Artist(id: String) -> Element {
    let key = format!("artist {id}");
    let (page, again) = use_page(key, move |online| {
        Ok(Arc::new(online.youtube()?.artist(&id)?))
    });
    rsx! {
        match page {
            Load::Waiting => rsx! { Loading {} },
            Load::Failed(why) => rsx! { Failed { why: why.to_string(), again } },
            Load::Ready(page) => rsx! { About { key: "{page.id}", page: Arc::clone(&page) } },
        }
    }
}

fn css([r, g, b]: [u8; 3]) -> String {
    format!("rgb({r}, {g}, {b})")
}

/// Whether white text is readable on it.
fn is_dark([r, g, b]: [u8; 3]) -> bool {
    let linear = |v: u8| {
        let c = f64::from(v) / 255.0;
        match c <= 0.03928 {
            true => c / 12.92,
            false => ((c + 0.055) / 1.055).powf(2.4),
        }
    };
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b) < 0.34
}

#[component]
fn About(page: ReadSignal<Arc<ArtistPage>>) -> Element {
    let runtime = use_runtime();
    let page_now = page();
    let mut arrived = use_signal(Vec::<String>::new);
    let apple = use_artist_art(page_now.name.clone());
    // Use Apple's picture instead of YouTube's only when it is animated or a banner.
    let banner = apple
        .as_ref()
        .filter(|(art, clip)| clip.is_some() || art.is_banner);
    let hero = page_now
        .hero_image
        .as_ref()
        .map(|a| ciel_core::pictures::sized(a, 1920));
    let sampled = use_artwork_color(match banner {
        Some(_) => None,
        None => hero.clone(),
    });
    let tint = match banner {
        Some((art, _)) => Some(Tint {
            background: css(art.background),
            dark: is_dark(art.background),
            accent: None,
        }),
        None => sampled.clone(),
    };
    use_page_tint(tint);
    let colour = match banner {
        Some((art, _)) => {
            let other = art.key.filter(|key| *key != art.background);
            let accent = Some(art.accent).filter(|accent| *accent != art.background);
            other.or(accent).map(css)
        }
        None => sampled.and_then(|tint| tint.accent),
    };
    use_artist_icon(colour);

    let from = actions::source(
        &fill("{name}: Top Songs", &[("name", &page_now.name)]),
        SourceKind::Artist,
        Some(&page_now.id),
    );
    let (tracks, source) = (page_now.top_songs.clone(), from.clone());
    let play_style = banner.map(|(art, _)| {
        let dark = is_dark(art.background);
        let fill = art
            .key
            .map_or_else(|| if dark { "#ffffff" } else { "#111111" }.to_owned(), css);
        format!("--play-fill: {fill}; --play-glyph: {}", css(art.background))
    });
    let logo = apple.as_ref().and_then(|(art, _)| art.logo.clone());
    let signature = use_signature(page_now.name.clone());
    // If the header shows Apple's lettering, put the signature under the About text.
    let signed = signature.clone().filter(|_| logo.is_some());
    let about = page_now
        .description
        .clone()
        .filter(|about| !about.is_empty());
    let actions_top = if cfg!(target_os = "macos") {
        "top-4"
    } else {
        "top-[52px]"
    };
    let artwork = banner.map(|(art, _)| art.picture.clone()).or(hero.clone());
    let follow = Item {
        kind: Kind::Artist,
        id: page_now.id.clone(),
        title: page_now.name.clone(),
        subtitle: tr("Artist").to_owned(),
        thumbnail: page_now.hero_image.clone(),
        ..Item::default()
    };
    let release = latest_release(&page_now.shelves);
    let see_all = page_now
        .top_songs_see_all
        .clone()
        .map(|link| Route::Browse {
            id: link.browse_id,
            params: link.params,
            title: fill("Top Songs, {name}", &[("name", &page_now.name)]),
        });
    rsx! {
        header {
            class: "relative w-full min-h-[340px] max-h-[min(704px,82vh)] overflow-hidden",
            style: "aspect-ratio: 1165 / 604",
            BackButton { overlay: true, class: "absolute top-4 left-(--body-gutter) z-2" }
            ArtistActions { page, artwork, class: "absolute {actions_top} right-(--body-gutter) z-2" }
            div { class: "relative size-full",
                if let Some(hero) = hero {
                    if banner.is_none() {
                        img { class: "absolute inset-0 size-full object-cover opacity-0 transition-opacity duration-250 ease-in-out data-loaded:opacity-100", style: "object-position: 50% 22%", src: "{hero}", alt: "", referrerpolicy: "no-referrer", draggable: "false",
                            "data-loaded": arrived().contains(&hero).then_some("true"),
                            onload: move |_| arrived.write().push(hero.clone()),
                        }
                    }
                }
                if let Some((art, clip)) = banner {
                    img { class: "absolute inset-0 size-full object-cover opacity-0 transition-opacity duration-400 ease-in-out data-loaded:opacity-100", style: "object-position: 50% 22%", src: "{art.picture}", alt: "", referrerpolicy: "no-referrer", draggable: "false",
                        "data-loaded": arrived().contains(&art.picture).then_some("true"),
                        onload: {
                            let picture = art.picture.clone();
                            move |_| arrived.write().push(picture.clone())
                        },
                    }
                    if let Some(clip) = clip {
                        video { class: "absolute inset-0 size-full object-cover opacity-0 transition-opacity duration-400 ease-in-out data-loaded:opacity-100", src: "{clip}", autoplay: true, r#loop: true, muted: true, "playsinline": "true", "aria-hidden": "true",
                            "data-loaded": arrived().contains(clip).then_some("true"),
                            oncanplay: {
                                let clip = clip.clone();
                                move |_| arrived.write().push(clip.clone())
                            },
                        }
                    }
                }
            }
            // Fade the left and bottom edges into the page.
            div { class: "pointer-events-none absolute inset-0 z-1 [backdrop-filter:blur(24px)] [mask-image:linear-gradient(90deg,#000_0%,#000_4%,transparent_16%)] max-sm:hidden", "aria-hidden": "true" }
            div { class: "pointer-events-none absolute inset-0 z-1 bg-[linear-gradient(90deg,var(--page-tint,var(--pageBG))_0%,color-mix(in_srgb,var(--page-tint,var(--pageBG))_86%,transparent)_3%,color-mix(in_srgb,var(--page-tint,var(--pageBG))_48%,transparent)_8%,color-mix(in_srgb,var(--page-tint,var(--pageBG))_14%,transparent)_13%,transparent_18%)] max-sm:hidden", "aria-hidden": "true" }
            div { class: "pointer-events-none absolute inset-0 z-1 bg-[linear-gradient(180deg,transparent_45%,color-mix(in_srgb,var(--page-tint,var(--pageBG))_70%,transparent)_80%,var(--page-tint,var(--pageBG))_100%)]", "aria-hidden": "true" }
            div { class: "absolute inset-x-0 bottom-6 z-2 flex flex-col items-center gap-1.5 px-(--body-gutter) text-center",
                Name { name: page_now.name.clone(), logo, signature }
                if let Some(audience) = page_now.audience.clone() {
                    p { class: "type-callout-emphasized text-secondary", "{audience}" }
                }
                div { class: "mt-2.5 flex items-center gap-5",
                    DownloadButton { page }
                    button {
                        class: "grid size-14 place-items-center rounded-full bg-(--play-fill,var(--keyColorBG)) text-(--play-glyph,#fff) shadow-[0_2px_6px_-4px_#0006,inset_0_0_2px_#ffffff1a] disabled:opacity-40 enabled:hover:scale-[1.04]",
                        style: play_style,
                        "aria-label": "Play {page_now.name}",
                        disabled: tracks.is_empty(),
                        onclick: move |_| runtime.play_list(tracks.clone(), 0, source.clone()),
                        Icon { name: "PlayFill", size: 26 }
                    }
                    FollowButton { artist: follow, subscribed: page_now.subscribed }
                }
            }
        }
        if !page_now.top_songs.is_empty() || release.is_some() {
            Latest { release, tracks: page_now.top_songs.clone(), see_all, source: from }
        }
        for (place, shelf) in page_now.shelves.clone().into_iter().enumerate() {
            ShelfRow { key: "{place}-{shelf.title}", shelf }
        }
        if about.is_some() || signed.is_some() {
            section { class: "mx-(--body-gutter) mt-3 mb-10 flex flex-col gap-6 md:flex-row md:items-center md:gap-10", "aria-label": "About {page_now.name}",
                div { class: "min-w-0 md:max-w-[720px] md:flex-1",
                    h2 { class: "type-title-2-emphasized", "About {page_now.name}" }
                    if let Some(about) = about {
                        p { class: "mt-2 max-w-[720px] type-body-tall whitespace-pre-line text-secondary", "{about}" }
                    }
                }
                if let Some(shown) = signed {
                    AboutSignature { name: page_now.name.clone(), shown }
                }
            }
        }
    }
}

/// The artist name, replaced by Apple's lettering once loaded, or the artist's signature
/// when Apple has none.
#[component]
fn Name(name: String, logo: Option<(String, f64)>, signature: Option<Shown>) -> Element {
    let mut drawn = use_signal(String::new);
    if let (None, Some(shown)) = (&logo, signature) {
        return rsx! {
            div { class: "flex w-full flex-col items-center",
                HeaderSignature { name, shown }
            }
        };
    }
    let address = logo.map(|(address, _)| address);
    let shown = address.as_ref().is_some_and(|a| *a == drawn());
    rsx! {
        div { class: "flex w-full flex-col items-center",
            h1 {
                class: "type-header-emphasized text-[clamp(34px,5vw,64px)] leading-[1.05] text-primary [[data-tint=dark]_&]:[text-shadow:0_2px_20px_#00000059] [[data-theme=dark]_&]:[text-shadow:0_2px_20px_#00000059] [[data-tint=light]_&]:[text-shadow:none] data-logo:w-full data-logo:[text-shadow:none]",
                "data-logo": shown.then_some("true"),
                if !shown {
                    "{name}"
                }
                if let Some(address) = address {
                    img {
                        key: "{address}",
                        class: if shown { "mx-auto mt-0 mb-1.5 block h-auto max-h-[min(calc((100vw-var(--web-navigation-width))/1.93*0.3),21vh)] w-auto max-w-[min(82%,640px)] [filter:drop-shadow(0_2px_16px_#00000040)]" } else { "hidden" },
                        src: "{address}",
                        alt: "{name}",
                        referrerpolicy: "no-referrer",
                        onload: {
                            move |_| drawn.set(address.clone())
                        },
                    }
                }
            }
        }
    }
}
