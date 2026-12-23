//! The colour taken from a cover.

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use dioxus::prelude::*;
use serde::Deserialize;

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Tint {
    /// Darkens dark covers so text stays readable.
    pub background: String,
    pub dark: bool,
    /// A colourful one from the cover, unless it is grey all over.
    pub accent: Option<String>,
}

/// Averages a tiny copy of the cover on a canvas, as the web does.
const MEASURE: &str = r#"
let url = await dioxus.recv();
if (/(googleusercontent|ggpht)\.com/.test(url)) url = url.replace(/=[^/=]*$/, '') + '=w60-h60-l90-rj';
const image = new Image();
image.crossOrigin = 'anonymous';
image.referrerPolicy = 'no-referrer';
image.src = url;
try { await image.decode(); } catch { return; }
const canvas = document.createElement('canvas');
canvas.width = canvas.height = 8;
const context = canvas.getContext('2d', { willReadFrequently: true });
context.drawImage(image, 0, 0, 8, 8);
const { data } = context.getImageData(0, 0, 8, 8);
let r = 0, g = 0, b = 0, best = 0, colourful = null;
for (let i = 0; i < data.length; i += 4) {
  const [pr, pg, pb] = [data[i], data[i + 1], data[i + 2]];
  r += pr; g += pg; b += pb;
  const chroma = Math.max(pr, pg, pb) - Math.min(pr, pg, pb);
  const luma = 0.2126 * pr + 0.7152 * pg + 0.0722 * pb;
  const score = chroma * (1 - Math.abs(luma - 130) / 160);
  if (chroma >= 24 && luma >= 28 && luma <= 232 && score > best) { best = score; colourful = [pr, pg, pb]; }
}
const n = data.length / 4;
[r, g, b] = [r / n, g / n, b / n];
const hex = (rgb) => '#' + rgb.map((v) => Math.round(v).toString(16).padStart(2, '0')).join('');
const grey = Math.max(r, g, b) - Math.min(r, g, b) < 20;
const luminance = (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
const dark = luminance < 0.6;
const k = dark ? Math.min(1, 0.55 / Math.max(luminance, 0.05)) * 0.6 : 1;
const scale = (v) => Math.round(dark ? Math.min(v * k, 90) : v);
dioxus.send({ background: `rgb(${scale(r)}, ${scale(g)}, ${scale(b)})`, dark,
  accent: colourful ? hex(colourful) : grey ? null : hex([r, g, b]) });
"#;

pub fn use_artwork_color(url: Option<String>) -> Option<Tint> {
    let found = use_resource(use_reactive!(|(url,)| async move {
        let url = url?;
        let mut measure = document::eval(MEASURE);
        measure.send(url).ok()?;
        measure.recv::<Tint>().await.ok()
    }));
    found.read().clone().flatten()
}

/// Tints the scrolling page with the colour while the page asking is open.
pub fn use_page_tint(tint: Option<Tint>) {
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    let owner = use_hook(|| NEXT.fetch_add(1, Relaxed));
    use_effect(use_reactive!(|(tint,)| {
        let Some(tint) = tint else {
            return;
        };
        let set = document::eval(
            r#"const [owner, colour, tone] = await dioxus.recv();
            const page = document.getElementById('scrollable-page');
            if (!page) return;
            page.dataset.tintOwner = owner;
            page.style.setProperty('--page-tint', colour);
            page.dataset.tint = tone;"#,
        );
        let tone = if tint.dark { "dark" } else { "light" };
        let _ = set.send((owner.to_string(), tint.background, tone));
    }));
    use_drop(move || {
        let clear = document::eval(
            r#"const owner = await dioxus.recv();
            const page = document.getElementById('scrollable-page');
            if (!page || page.dataset.tintOwner !== owner) return;
            page.style.removeProperty('--page-tint');
            delete page.dataset.tint;"#,
        );
        let _ = clear.send(owner.to_string());
    });
}

/// Tints the sidebar's symbols with an artist's colour while their page is open.
pub fn use_artist_icon(colour: Option<String>) {
    use_effect(use_reactive!(|(colour,)| {
        let set = document::eval(
            r#"const colour = await dioxus.recv();
            const root = document.documentElement;
            if (colour) root.style.setProperty('--artist-icon', colour);
            else root.style.removeProperty('--artist-icon');"#,
        );
        let _ = set.send(colour);
    }));
    use_drop(|| {
        document::eval("document.documentElement.style.removeProperty('--artist-icon')");
    });
}
