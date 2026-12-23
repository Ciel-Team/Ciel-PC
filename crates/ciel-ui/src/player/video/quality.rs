//! Video quality: a small button showing the height, which opens the list of heights.

use dioxus::prelude::*;

use super::{AUTO, KEPT, Video};
use crate::i18n::{fill, tr};
use crate::{
    state::use_runtime,
    ui::popover::{MenuHeader, MenuItem, MenuSeparator, Popover},
};

/// How a height is named: the marketing name where there is one.
fn label(height: u32) -> String {
    match height {
        4320.. => "8K".into(),
        2160.. => "4K".into(),
        1440.. => "2K".into(),
        1080.. => "FullHD".into(),
        720.. => "HD".into(),
        height => fill("{height}p", &[("height", &height)]),
    }
}

/// Hidden until the video has at least two heights.
#[component]
pub fn QualitySwitcher(heights: Vec<u32>) -> Element {
    let runtime = use_runtime();
    let mut chosen = use_context::<Video>().chosen;
    let mut open = use_signal(|| false);
    if heights.len() < 2 {
        return rsx! {};
    }
    // The height used for this video: the tallest up to the chosen one.
    let most = chosen().unwrap_or(AUTO);
    let shown = heights.iter().copied().find(|h| *h <= most);
    let selected = shown.or_else(|| heights.last().copied()).unwrap_or(most);
    let reading = label(selected);
    let said = match chosen() {
        None => fill("Auto ({reading})", &[("reading", &reading)]),
        Some(_) => reading.clone(),
    };
    let choose = use_callback(move |height: Option<u32>| {
        chosen.set(height);
        runtime.online().keep(KEPT, height.unwrap_or(0).into());
        open.set(false);
    });
    rsx! {
        button { class: "grid h-7 min-w-11 place-items-center overflow-hidden rounded-[8px] bg-white/10 px-2 [backdrop-filter:saturate(1.8)_blur(18px)] [interpolate-size:allow-keywords] [transition:width_0.3s_ease-in-out,background-color_0.1s_ease-in-out,opacity_0.3s_ease-in-out] hover:bg-white/20",
            "aria-haspopup": "menu",
            "aria-label": fill("Video quality: {said}", &[("said", &said)]),
            onclick: move |_| open.set(true),
            span { key: "{reading}", class: "animate-morph type-[700_11px/14px] tracking-[0.04em] text-white/70 tabular-nums mix-blend-plus-lighter motion-reduce:animate-none",
                "{reading}"
            }
        }
        if open() {
            Popover { place: "below-end", label: tr("Video quality"), onclose: move |()| open.set(false),
                MenuItem {
                    checked: chosen().is_none(),
                    trailing: chosen().is_none().then(|| rsx! { "{label(selected)}" }),
                    onselect: move |()| choose.call(None),
                    {tr("Auto")}
                }
                MenuSeparator {}
                MenuHeader { {tr("Quality")} }
                for height in heights {
                    MenuItem {
                        key: "{height}",
                        checked: chosen().is_some() && selected == height,
                        trailing: rsx! { {fill("{height}p", &[("height", &height)])} },
                        onselect: move |()| choose.call(Some(height)),
                        "{label(height)}"
                    }
                }
            }
        }
    }
}
