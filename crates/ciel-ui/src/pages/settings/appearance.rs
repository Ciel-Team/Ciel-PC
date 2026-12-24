//! Settings › Appearance: theme, icon, colours, artwork and lyrics.

use ciel_core::{apple::Quality, lyrics::Settings};
use ciel_runtime::motion;
use dioxus::prelude::*;
use serde_json::json;

use super::{
    accent::AccentPicker,
    kit::{CONTROL_ROW, Frame, GROUP, Pills, ROW, ROW_DETAIL, ROW_ICON, ROW_TEXT, Toggle},
    lyric_sources::LyricSources,
    models::ModelRow,
    signature::ArtistSignatures,
};
use crate::i18n::tr;
use crate::{
    app_icon::{self, AppIcon},
    icons::Icon,
    look::{Look, Looks, PALETTES},
    panel::LyricsChoices,
    state::use_runtime,
};

const CARD_HEADING: &str = "type-title-3-emphasized text-primary";
const CARD_NOTE: &str = "mt-1 type-callout text-secondary";

#[component]
pub fn Appearance() -> Element {
    let runtime = use_runtime();
    let Looks(mut looks) = use_context();
    let look = looks.read().clone();
    let change = use_callback(move |to: Look| {
        to.keep(runtime.online());
        looks.set(to);
    });
    let mut sources = use_signal(|| false);
    rsx! {
        Frame { title: tr("Appearance"),
            Basics { look: look.clone(), change }
            IconPicker {}
            Colors { look: look.clone(), change }
            Artwork { look, change }
            section { class: "{GROUP} mt-3",
                ArtistSignatures {}
                button {
                    r#type: "button",
                    class: "{CONTROL_ROW} w-full text-start",
                    onclick: move |_| sources.set(true),
                    span { class: ROW_ICON, "aria-hidden": "true", Icon { name: "QuoteBubble", size: 18 } }
                    span { class: ROW_TEXT,
                        span { {tr("Lyric Sources")} }
                        span { class: ROW_DETAIL, {tr("Order and enabled providers")} }
                    }
                    Icon { name: "ChevronRight", size: 16, class: "text-tertiary" }
                }
            }
            Timing {}
        }
        if sources() {
            LyricSources { onclose: move |()| sources.set(false) }
        }
    }
}

/// Theme, motion and blur.
#[component]
fn Basics(look: Look, change: Callback<Look>) -> Element {
    let [stilling, clearing] = [(); 2].map(|()| look.clone());
    rsx! {
        section { class: GROUP,
            div { class: "{ROW} gap-4",
                span { class: ROW_ICON, "aria-hidden": "true", Icon { name: "Paintpalette", size: 18 } }
                span { class: "flex-1", {tr("Theme")} }
                Pills {
                    label: tr("Theme"),
                    value: look.theme.clone(),
                    options: &[("dark", "Dark"), ("system", "System"), ("light", "Light")],
                    onchange: {
                        let look = look.clone();
                        move |theme: &'static str| change.call(Look { theme: theme.into(), ..look.clone() })
                    },
                }
            }
            Toggle {
                label: tr("Reduce motion"),
                detail: tr("Still the whole app, icons and backgrounds included, as the system setting does."),
                icon: "GaugeWithNeedle",
                checked: look.reduce_motion,
                onchange: move |on| change.call(Look { reduce_motion: on, ..stilling.clone() }),
            }
            Toggle {
                label: tr("Reduce blur"),
                detail: tr("Plain panels instead of frosted glass. Faster on older computers."),
                icon: "SquareStack",
                checked: look.reduce_blur,
                onchange: move |on| change.call(Look { reduce_blur: on, ..clearing.clone() }),
            }
        }
    }
}

/// The colour of the surfaces, and of what is highlighted.
#[component]
fn Colors(look: Look, change: Callback<Look>) -> Element {
    rsx! {
        section { class: "{GROUP} mt-3 p-4", "aria-label": tr("Ciel colors"),
            h2 { class: CARD_HEADING, {tr("Color theme")} }
            p { class: CARD_NOTE, {tr("Choose the colors of the app surfaces.")} }
            div { class: "mt-3 grid grid-cols-3 gap-2",
                for (id, label, colors) in PALETTES.map(|(id, label, colors)| (id, tr(label), colors)) {
                    button {
                        key: "{id}",
                        r#type: "button",
                        "aria-pressed": "{look.palette == id}",
                        class: "min-w-0 rounded-xl p-1.5 text-start outline-none focus-visible:ring-2 focus-visible:ring-key",
                        class: if look.palette == id { "ring-2 ring-key" } else { "bg-quaternary hover:bg-quinary" },
                        onclick: {
                            let look = look.clone();
                            move |_| change.call(Look { palette: id.into(), ..look.clone() })
                        },
                        span {
                            class: "block h-12 rounded-lg border border-white/15",
                            style: "background: linear-gradient(150deg, {colors[0]}, {colors[1]}, {colors[2]})",
                        }
                        span { class: "flex items-center justify-between gap-1 px-1 pt-1.5 type-callout-emphasized text-primary",
                            "{label}"
                            if look.palette == id {
                                Icon { name: "Checkmark", size: 14 }
                            }
                        }
                    }
                }
            }
            AccentPicker { look: look.clone(), onchange: move |to| change.call(to) }
            div { class: "-mx-4 -mb-4 mt-4",
                Toggle {
                    label: tr("Tint icons"),
                    detail: tr("Paint the icons with the accent, moving when it does. Off keeps them monochrome."),
                    icon: "Sparkles",
                    checked: look.tint_icons,
                    onchange: move |on| change.call(Look { tint_icons: on, ..look.clone() }),
                }
            }
        }
    }
}

/// Apple Music's pictures, and the look of the full-screen player.
#[component]
fn Artwork(look: Look, change: Callback<Look>) -> Element {
    let runtime = use_runtime();
    let mut pictures = use_signal({
        let runtime = runtime.clone();
        move || motion::Settings::read(runtime.online())
    });
    let keep_pictures = use_callback(move |to: motion::Settings| {
        to.keep(runtime.online());
        pictures.set(to);
    });
    let now = pictures();
    let starring = look.clone();
    let sharpening = look.clone();
    rsx! {
        section { class: "{GROUP} mt-3",
            Toggle {
                label: tr("Artist Art"),
                detail: tr("Artist pages take Apple Music’s photo, logo and colour."),
                icon: "Photo",
                checked: now.artist_art,
                onchange: move |artist_art| keep_pictures.call(motion::Settings { artist_art, ..now }),
            }
            Toggle {
                label: tr("Animated Artwork"),
                detail: tr("Moving covers from Apple Music. Off on metered data or reduced motion."),
                icon: "Sparkles",
                checked: now.motion,
                onchange: move |motion| keep_pictures.call(motion::Settings { motion, ..now }),
            }
            if now.motion {
                div { class: "{ROW} gap-4",
                    span { class: ROW_ICON, "aria-hidden": "true", Icon { name: "GaugeWithNeedle", size: 18 } }
                    span { class: ROW_TEXT,
                        span { {tr("Animated Artwork Quality")} }
                        span { class: ROW_DETAIL,
                            {tr("Auto adjusts to your connection speed; High uses max quality with fallback.")}
                        }
                    }
                    Pills {
                        label: tr("Animated Artwork Quality"),
                        value: match now.motion_quality {
                            Quality::Auto => "auto",
                            Quality::High => "high",
                            Quality::Low => "low",
                        },
                        options: &[("auto", "Auto"), ("high", "High"), ("low", "Low")],
                        onchange: move |to: &'static str| {
                            let motion_quality = match to {
                                "high" => Quality::High,
                                "low" => Quality::Low,
                                _ => Quality::Auto,
                            };
                            keep_pictures.call(motion::Settings { motion_quality, ..now });
                        },
                    }
                }
            }
            div { class: "{ROW} gap-4",
                span { class: ROW_ICON, "aria-hidden": "true", Icon { name: "SquareStack", size: 18 } }
                span { class: "flex-1", {tr("Interface Style")} }
                Pills {
                    label: tr("Interface Style"),
                    value: look.full_screen.clone(),
                    options: &[("simple", "Simple"), ("glassy", "Glassy")],
                    onchange: {
                        move |to: &'static str| change.call(Look { full_screen: to.into(), ..look.clone() })
                    },
                }
            }
            Toggle {
                label: tr("Best part button"),
                detail: tr("A button on the cover that jumps to the section people replay most"),
                icon: "StarFill",
                checked: starring.best_part,
                onchange: move |best_part| change.call(Look { best_part, ..starring.clone() }),
            }
            Toggle {
                label: tr("Sharpen artwork"),
                detail: tr("Crisper small covers and Spotify Canvas"),
                icon: "Photo",
                checked: sharpening.sharpen,
                onchange: move |sharpen| change.call(Look { sharpen, ..sharpening.clone() }),
            }
            // The model that upscales the covers.
            ModelRow { at: 4 }
        }
    }
}

/// Whether to wait for word-by-word lyrics.
#[component]
fn Timing() -> Element {
    let runtime = use_runtime();
    let LyricsChoices(mut lyrics) = use_context();
    let syllables = lyrics.read().prefer_syllables;
    rsx! {
        section { class: "{GROUP} mt-3",
            Toggle {
                label: tr("Prefer syllable timing"),
                detail: tr("Keep looking past a line-timed answer for a word-timed one."),
                icon: "Waveform",
                checked: syllables,
                onchange: move |on| {
                    let to = Settings { prefer_syllables: on, ..lyrics.peek().clone() };
                    runtime.online().keep(Settings::KEY, json!(to));
                    lyrics.set(to);
                },
            }
        }
    }
}

/// The window, tray and shortcut icon.
#[component]
fn IconPicker() -> Element {
    let runtime = use_runtime();
    let AppIcon(mut icon) = use_context();
    rsx! {
        section { class: "{GROUP} mt-3 p-4", "aria-label": tr("Ciel icon"),
            h2 { class: CARD_HEADING, {tr("Ciel icon")} }
            p { class: CARD_NOTE,
                {tr("Choose the desktop window and extension toolbar icon. The in-app mark follows your theme.")}
            }
            div { class: "mt-3 grid grid-cols-2 gap-2 sm:grid-cols-4",
                for choice in &app_icon::CHOICES {
                    button {
                        key: "{choice.id}",
                        r#type: "button",
                        "aria-pressed": "{icon() == choice.id}",
                        class: "min-w-0 rounded-xl p-2 text-start outline-none focus-visible:ring-2 focus-visible:ring-key",
                        class: if icon() == choice.id { "ring-2 ring-key" } else { "bg-quaternary hover:bg-quinary" },
                        onclick: {
                            let runtime = runtime.clone();
                            move |_| {
                                app_icon::keep(runtime.online(), choice.id);
                                icon.set(choice.id);
                            }
                        },
                        span { class: "grid h-16 place-items-center rounded-lg", style: "background: {choice.backdrop}",
                            img {
                                src: app_icon::picture(choice.id),
                                width: "48",
                                height: "48",
                                alt: "",
                                draggable: "false",
                            }
                        }
                        span { class: "flex items-center justify-between gap-1 pt-1.5 type-callout-emphasized text-primary",
                            {tr(choice.label)}
                            if icon() == choice.id {
                                Icon { name: "Checkmark", size: 14 }
                            }
                        }
                    }
                }
            }
        }
    }
}
