//! Settings › Downloads.

use ciel_runtime::files::DOWNLOADS;
use dioxus::prelude::*;
use serde_json::{Value, json};

use super::kit::{CONTROL_ROW, Frame, GROUP, ROW_DETAIL, ROW_ICON, ROW_TEXT, Toggle};
use crate::i18n::tr;
use crate::{icons::Icon, state::use_runtime, ui::form::Select};

const QUALITIES: [(&str, &str, &str); 4] = [
    (
        "auto",
        "Auto",
        "Uses a download-capable addon when available, or falls back to YouTube M4A.",
    ),
    (
        "lossless",
        "Lossless (addons)",
        "Requests lossless FLAC/ALAC from addons first, falling back to YouTube M4A.",
    ),
    (
        "high",
        "High (YouTube)",
        "Saves YouTube’s highest-bitrate M4A audio without asking addons.",
    ),
    (
        "standard",
        "Standard (~128 kbps)",
        "Saves smaller ~128 kbps YouTube M4A files without asking addons.",
    ),
];

#[component]
pub fn Downloads() -> Element {
    let runtime = use_runtime();
    let mut kept = use_signal({
        let runtime = runtime.clone();
        move || {
            let saved = runtime.online().store().settings.get(DOWNLOADS).cloned();
            saved.filter(Value::is_object).unwrap_or_else(|| json!({}))
        }
    });
    let keep = use_callback(move |(key, value): (&'static str, Value)| {
        let mut next = kept.peek().clone();
        next[key] = value;
        runtime.online().keep(DOWNLOADS, next.clone());
        kept.set(next);
    });
    let quality = kept.read()["quality"].as_str().unwrap_or("auto").to_owned();
    let detail = QUALITIES.iter().find(|(value, ..)| *value == quality);
    let detail = tr(detail.map_or(QUALITIES[0].2, |(.., detail)| detail));
    let options: Vec<(String, String)> = QUALITIES
        .iter()
        .map(|(value, label, _)| ((*value).to_owned(), tr(label).to_owned()))
        .collect();
    rsx! {
        Frame { title: tr("Downloads"),
            section { class: GROUP,
                div { class: "{CONTROL_ROW} cursor-default",
                    span { class: ROW_ICON, "aria-hidden": "true", Icon { name: "ArrowDownCircle", size: 18 } }
                    span { class: ROW_TEXT,
                        span { {tr("Download Quality")} }
                        span { class: ROW_DETAIL, "{detail}" }
                    }
                    Select {
                        label: tr("Download Quality"),
                        value: quality,
                        options,
                        onchange: move |picked: String| keep.call(("quality", json!(picked))),
                    }
                }
                Toggle {
                    label: tr("Download Lyrics with Songs"),
                    detail: tr("Save synced lyrics alongside downloaded songs in Ciel/lyrics and embed lyrics tags."),
                    icon: "QuoteBubble",
                    checked: kept.read()["downloadLyrics"] != false,
                    onchange: move |on| keep.call(("downloadLyrics", json!(on))),
                }
                Toggle {
                    label: tr("Download animated song art"),
                    detail: tr("Save Apple Music or Spotify motion artwork alongside downloaded songs."),
                    icon: "Sparkles",
                    checked: kept.read()["downloadAnimatedArt"] == true,
                    onchange: move |on| keep.call(("downloadAnimatedArt", json!(on))),
                }
            }
        }
    }
}
