//! An artist's handwritten signature, used instead of the name when Apple has no
//! lettering, or under the About text.

use std::io::Cursor;

use base64::{Engine, engine::general_purpose::STANDARD};
use ciel_core::signature::{self, Settings};
use ciel_runtime::online::Online;
use dioxus::prelude::*;

use crate::i18n::tr;
use crate::state::use_runtime;

/// A signature ready to draw.
#[derive(Clone, PartialEq)]
pub struct Shown {
    src: String,
    aspect: f64,
    svg: bool,
    /// Plain ink: white on dark pages, black on light ones.
    ink: bool,
}

pub fn use_signature(artist: String) -> Option<Shown> {
    let runtime = use_runtime();
    let found = use_resource(use_reactive!(|(artist,)| {
        let online = runtime.online().clone();
        async move {
            let found = tokio::task::spawn_blocking(move || lookup(&online, &artist));
            found.await.ok().flatten()
        }
    }));
    found.read().clone().flatten()
}

fn lookup(online: &Online, artist: &str) -> Option<Shown> {
    let saved = Settings::from(online.store().settings.get(Settings::KEY));
    if !saved.enabled || !signature::valid(&saved.api_url) || artist.trim().is_empty() {
        return None;
    }
    let found = signature::find(&online.servers, &saved.api_url, artist);
    let found = found
        .map_err(|why| eprintln!("artist signature: {why:#}"))
        .ok()??;
    let cleaned = match found.svg {
        true => None,
        false => signature::picture(&online.servers, &found.image).and_then(|bytes| ink(&bytes)),
    };
    let scan = cleaned.is_some();
    Some(Shown {
        src: cleaned.unwrap_or(found.image),
        aspect: found.aspect.clamp(0.4, 6.0),
        svg: found.svg,
        ink: found.svg || scan,
    })
}

/// Turns a scan of dark ink on white paper into just the strokes (as the phone does).
/// `None` for other pictures, which show unchanged.
fn ink(bytes: &[u8]) -> Option<String> {
    let mut picture = image::load_from_memory(bytes).ok()?.into_rgba8();
    let light = |[r, g, b, _]: [u8; 4]| {
        (0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b)) / 255.0
    };
    let pixels = picture.pixels().len();
    let paper = picture.pixels().filter(|p| light(p.0) >= 0.92).count();
    if pixels == 0 || (paper as f32) < pixels as f32 * 0.55 {
        return None;
    }
    for pixel in picture.pixels_mut() {
        let darkness = (1.0 - light(pixel.0)).max(0.0);
        let alpha = darkness * f32::from(pixel.0[3]);
        pixel.0 = [0, 0, 0, alpha.round() as u8];
    }
    let mut png = Cursor::new(Vec::new());
    picture.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(format!(
        "data:image/png;base64,{}",
        STANDARD.encode(png.into_inner())
    ))
}

#[component]
fn SignedBy(name: String, #[props(default)] class: &'static str) -> Element {
    rsx! {
        p { class: "type-callout text-secondary {class}",
            {tr("Signed by ")}
            span { class: "font-semibold text-primary", "{name}" }
        }
    }
}

fn ink_class(shown: &Shown) -> &'static str {
    match (shown.ink, shown.svg) {
        (true, true) => "ciel-ink",
        (true, false) => "ciel-ink ciel-scan",
        _ => "",
    }
}

/// In the header, where the name would be.
#[component]
pub fn HeaderSignature(name: String, shown: Shown) -> Element {
    let mut drawn = use_signal(String::new);
    let loaded = *drawn.read() == shown.src;
    let size = match shown.svg {
        true => {
            "mx-auto mt-0 mb-1 block h-[clamp(56px,11vh,112px)] w-auto max-w-[min(57%,448px)] object-contain"
        }
        false => {
            "mx-auto mt-0 mb-1 block h-auto max-h-[min(calc((100vw-var(--web-navigation-width))/1.93*0.21),14.7vh)] w-auto max-w-[min(57%,448px)] object-contain [filter:drop-shadow(0_2px_12px_#00000033)]"
        }
    };
    let (ink, src, aspect) = (ink_class(&shown), shown.src.clone(), shown.aspect);
    rsx! {
        h1 {
            class: "type-header-emphasized text-[clamp(34px,5vw,64px)] leading-[1.05] text-primary [[data-tint=dark]_&]:[text-shadow:0_2px_20px_#00000059] [[data-theme=dark]_&]:[text-shadow:0_2px_20px_#00000059] [[data-tint=light]_&]:[text-shadow:none] data-logo:w-full data-logo:[text-shadow:none]",
            "data-logo": loaded.then_some("true"),
            if !loaded {
                "{name}"
            }
            img {
                key: "{src}",
                class: if loaded { "{size} {ink}" } else { "hidden" },
                style: "aspect-ratio: {aspect}",
                src: "{src}",
                alt: "{name}",
                referrerpolicy: "no-referrer",
                onload: move |_| drawn.set(src.clone()),
            }
        }
        if loaded {
            SignedBy { name: name.clone(), class: "mt-0.5 text-center" }
        }
    }
}

/// Beside the About text, when Apple's lettering has the header.
#[component]
pub fn AboutSignature(name: String, shown: Shown) -> Element {
    let mut drawn = use_signal(String::new);
    let loaded = *drawn.read() == shown.src;
    let widest = if shown.svg { 420 } else { 340 };
    let (ink, src, aspect) = (ink_class(&shown), shown.src.clone(), shown.aspect);
    rsx! {
        div { class: "flex flex-col items-start gap-2 md:flex-1 md:items-center md:justify-center md:pl-6",
            img {
                key: "{src}",
                class: if loaded { "h-24 w-auto max-w-[min(280px,100%)] object-contain md:h-auto md:max-h-[185px] md:w-full {ink}" } else { "hidden" },
                style: "aspect-ratio: {aspect}; max-width: min(100%, {widest}px)",
                src: "{src}",
                alt: "{name}",
                onload: move |_| drawn.set(src.clone()),
            }
            if loaded {
                SignedBy { name: name.clone(), class: "md:text-center" }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_scan_on_paper_loses_its_paper() {
        let png = |paper: u8| {
            let mut picture = image::RgbaImage::from_pixel(10, 10, image::Rgba([paper; 4]));
            picture.put_pixel(0, 0, image::Rgba([0, 0, 0, 255]));
            let mut out = Cursor::new(Vec::new());
            picture.write_to(&mut out, image::ImageFormat::Png).unwrap();
            out.into_inner()
        };
        let cleaned = ink(&png(255)).unwrap();
        let cleaned = STANDARD.decode(cleaned.split_once(',').unwrap().1).unwrap();
        let cleaned = image::load_from_memory(&cleaned).unwrap().into_rgba8();
        assert_eq!(cleaned.get_pixel(0, 0).0, [0, 0, 0, 255]);
        assert_eq!(cleaned.get_pixel(5, 5).0[3], 0);
        assert_eq!(ink(&png(100)), None);
    }
}
