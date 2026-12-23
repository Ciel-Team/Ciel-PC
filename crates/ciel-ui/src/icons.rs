//! The web app's icons, drawn from the same outlines.

use std::{
    collections::HashMap,
    sync::{
        LazyLock,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
};

use dioxus::prelude::*;
use serde::Deserialize;

#[derive(Deserialize)]
struct Symbol {
    #[serde(rename = "viewBox")]
    view_box: String,
    em: f64,
    layers: Vec<Layer>,
    stroke: Option<f64>,
}

#[derive(Deserialize)]
struct Layer {
    d: String,
    /// Cuts out of what is drawn under it.
    erase: bool,
    /// Which of the symbol's parts bounce together.
    group: u8,
}

/// These stay still, as in the Android player.
const STILL: [&str; 9] = [
    "PlayFill",
    "PauseFill",
    "ForwardEndFill",
    "BackwardEndFill",
    "Ellipsis",
    "ChevronRight",
    "ChevronDown",
    "ChevronLeft",
    "ArrowLeft",
];

/// Other icons bounce layer by layer when they appear, are pressed or change.
pub const SCRIPT: &str = r#"(() => {
  const calm = () => document.documentElement.hasAttribute('data-reduce-motion')
    || matchMedia('(prefers-reduced-motion: reduce)').matches;
  const running = new WeakMap(), length = 700.01, step = 216.67;
  const bounce = (icon) => {
    if (calm() || !icon.dataset.em) return;
    const layers = [...icon.querySelectorAll('[data-bounce-group]')];
    const groups = Math.max(...layers.map((layer) => +layer.dataset.bounceGroup)) + 1;
    running.get(icon)?.forEach((animation) => animation.cancel());
    running.set(icon, layers.map((layer) => {
      const delay = +layer.dataset.bounceGroup * Math.min(50, 150 / Math.max(1, groups));
      const y = (by) => 'translateY(' + by * icon.dataset.em + 'px)';
      const at = (ms, by, easing) => ({ offset: ms / length, transform: y(by), easing });
      return layer.animate([
        ...(delay > 0 ? [{ offset: 0, transform: y(0) }] : []),
        at(delay, 0, 'cubic-bezier(.55,0,.67,1)'),
        at(delay + step, -0.25, 'cubic-bezier(.45,0,.67,1)'),
        at(delay + 2 * step, 0.0906, 'cubic-bezier(.25,0,.55,1)'),
        { offset: 1, transform: y(0) },
      ], { duration: length });
    }));
  };
  const seen = new IntersectionObserver((entries) => {
    for (const entry of entries) if (entry.intersectionRatio >= 0.5) bounce(entry.target);
  }, { threshold: 0.5 });
  const watch = (icon) => { seen.unobserve(icon); seen.observe(icon); };
  const each = (node) => {
    if (node.nodeType !== 1) return;
    if (node.matches('svg[data-em]')) watch(node);
    node.querySelectorAll('svg[data-em]').forEach(watch);
  };
  addEventListener('click', (e) => {
    e.target.closest?.('button, a, [role=menuitem], [role=button]')?.querySelectorAll('svg[data-em]').forEach(bounce);
  }, true);
  new MutationObserver((changes) => {
    for (const change of changes) {
      if (change.type === 'childList') change.addedNodes.forEach(each);
      else if (change.target.dataset.em) watch(change.target);
    }
  }).observe(document, { childList: true, subtree: true, attributes: true, attributeFilter: ['data-symbol'] });
})();"#;

static SYMBOLS: LazyLock<HashMap<String, Symbol>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../assets/symbols.json")).expect("the symbols are built in")
});

/// Like Android and the web app, an icon fills 80% of its square.
fn square(view_box: &str) -> (String, [f64; 4]) {
    let mut numbers = view_box.split(' ').filter_map(|n| n.parse::<f64>().ok());
    let [left, top, width, height] = [(); 4].map(|()| numbers.next().unwrap_or_default());
    let side = width.max(height) / 0.8;
    let square = format!(
        "{} {} {side} {side}",
        left + (width - side) / 2.0,
        top + (height - side) / 2.0
    );
    (square, [left, top, width, height])
}

#[component]
pub fn Icon(
    name: &'static str,
    #[props(default = 24)] size: u32,
    #[props(default, into)] class: String,
    /// For the two symbols that swap places in one button.
    #[props(default)]
    visible: Option<bool>,
) -> Element {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let id = use_hook(|| NEXT.fetch_add(1, Relaxed));
    let Some(symbol) = SYMBOLS.get(name) else {
        return rsx! {};
    };
    let (view_box, [left, top, width, height]) = square(&symbol.view_box);
    let em = symbol.em;
    let (x, y, w, h) = (left - em, top - em, width + 2.0 * em, height + 2.0 * em);
    let (stroke, thick) = match symbol.stroke {
        Some(thick) => ("currentColor", thick),
        None => ("none", 0.0),
    };
    let mut masks = Vec::new();
    let mut drawing = rsx! {};
    for (index, layer) in symbol.layers.iter().enumerate() {
        let shape = rsx! {
            g { "data-bounce-group": "{layer.group}",
                path {
                    d: "{layer.d}",
                    stroke: "{stroke}",
                    stroke_width: "{thick}",
                    "stroke-linejoin": "round",
                }
            }
        };
        if layer.erase {
            let mask = format!("symbol-{id}-{index}");
            masks.push(rsx! {
                mask { id: "{mask}", "maskUnits": "userSpaceOnUse", x: "{x}", y: "{y}", width: "{w}", height: "{h}",
                    rect { x: "{x}", y: "{y}", width: "{w}", height: "{h}", fill: "white" }
                    g { fill: "black", stroke: "none", {shape} }
                }
            });
            drawing = rsx! {
                g { "mask": "url(#{mask})", {drawing} }
            };
        } else {
            drawing = rsx! {
                {drawing}
                {shape}
            };
        }
    }
    rsx! {
        svg {
            class: "{class}",
            width: "{size}",
            height: "{size}",
            view_box: "{view_box}",
            fill: "currentColor",
            overflow: "visible",
            "aria-hidden": "true",
            "data-visible": visible.map(|visible| visible.to_string()),
            "data-symbol": name,
            "data-em": (!STILL.contains(&name)).then(|| em.to_string()),
            defs { {masks.into_iter()} }
            {drawing}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_symbol_the_shell_names_is_there() {
        let named = "Magnifyingglass MusicNoteHouseFill SquareGrid2x2Fill DotRadiowavesLeftAndRight \
                     MusicNoteSquareStackFill Shuffle BackwardEndFill PlayFill PauseFill \
                     ForwardEndFill Repeat Repeat1 SpeakerSlash SpeakerWave1 SpeakerWave2 MusicNote \
                     Folder";
        for name in named.split_whitespace() {
            assert!(SYMBOLS.contains_key(name), "{name} is missing");
        }
    }
}
