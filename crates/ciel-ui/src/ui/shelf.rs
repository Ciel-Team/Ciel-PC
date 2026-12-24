//! A titled row that scrolls sideways.

use std::sync::Arc;

use ciel_core::{
    addons,
    model::{Layout, Shelf, Track},
    player::{Source, SourceKind},
};
use dioxus::prelude::*;

use crate::i18n::tr;
use crate::{
    actions,
    icons::Icon,
    nav::{Route, use_nav},
    ui::cards::{Card, PlaysRow, Tile, TrackCards},
};

pub const SECTION: &str = "pt-9 [content-visibility:auto] [contain-intrinsic-size:auto_280px]";
const HEADER: &str = "mx-(--shelf-gutter,var(--body-gutter)) mb-3.5 flex min-h-[22px] items-center type-title-2-emphasized";
const LIST: &str = "grid grid-flow-col grid-rows-[repeat(var(--rows),max-content)] auto-cols-(--xs-width) gap-x-2.5 gap-y-(--row-gap) -my-[15px] px-(--shelf-gutter,var(--body-gutter)) py-[15px] scroll-px-(--shelf-gutter,var(--body-gutter)) overflow-x-auto overflow-y-hidden overscroll-x-none snap-x snap-mandatory scroll-smooth motion-reduce:scroll-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden *:min-w-0 *:snap-start [--gap:20px] [--n:var(--cols-s)] min-[1260px]:[--n:var(--cols-m)] min-[1580px]:[--n:var(--cols-l)] min-[1940px]:[--n:var(--cols-xl)] lg:auto-cols-[calc((100%-(var(--n)-1)*var(--gap))/var(--n))] lg:gap-x-(--gap)";
const ARROW: &str = "absolute top-1/2 z-3 hidden h-13 w-7 -translate-y-1/2 place-items-center rounded-pill bg-thin-material text-secondary opacity-0 transition-[opacity,background-color,color] duration-(--duration-arrow) ease-in-out hover:text-primary disabled:pointer-events-none lg:grid lg:enabled:group-hover/shelf:opacity-100 lg:enabled:group-hover/shelf:[backdrop-filter:saturate(180%)_blur(16px)]";

/// Shelf behaviour in the page: arrows that page and dim at the ends, and mouse dragging.
pub const SCRIPT: &str = r#"(() => {
  const row = (el) => el.closest('[data-shelf-row]')?.querySelector('ul');
  const measure = (ul) => {
    const start = ul.scrollLeft <= 2, end = ul.scrollLeft + ul.clientWidth >= ul.scrollWidth - 2;
    ul.parentElement.querySelectorAll('button[data-page]').forEach((b) => {
      b.disabled = b.dataset.page === '-1' ? start : end;
    });
    ul.toggleAttribute('data-at-start', start && ul.classList.contains('live-pick-list'));
  };
  const sizes = new ResizeObserver((entries) => entries.forEach((e) => measure(e.target)));
  const watched = new WeakMap();
  new MutationObserver(() => document.querySelectorAll('[data-shelf-row] ul').forEach((ul) => {
    if (watched.get(ul) === ul.children.length) return;
    watched.set(ul, ul.children.length);
    sizes.observe(ul);
    measure(ul);
  })).observe(document, { childList: true, subtree: true });
  document.addEventListener('scroll', (e) => {
    if (e.target.matches?.('[data-shelf-row] ul')) measure(e.target);
  }, true);
  // Rows a mouse can pull sideways: shelves, and Replay’s cards.
  const DRAGGABLE = '[data-shelf-row] ul, .replay-card-row';
  let drag = null, dragged = false;
  const release = () => {
    if (!drag) return;
    ['scroll-snap-type', 'scroll-behavior', 'cursor', 'user-select'].forEach((p) => drag.ul.style.removeProperty(p));
    drag = null;
  };
  addEventListener('pointerdown', (e) => {
    dragged = false;
    const ul = e.target.closest?.(DRAGGABLE);
    if (ul && e.pointerType === 'mouse' && e.button === 0) drag = { ul, id: e.pointerId, x: e.clientX, from: ul.scrollLeft, on: false };
  }, true);
  addEventListener('pointermove', (e) => {
    if (!drag || drag.id !== e.pointerId) return;
    const delta = e.clientX - drag.x;
    if (!drag.on && Math.abs(delta) < 6) return;
    if (!drag.on) {
      drag.on = true;
      drag.ul.setPointerCapture(e.pointerId);
      drag.ul.style.scrollSnapType = 'none';
      // A shelf that glides would chase the pointer instead of staying under it.
      drag.ul.style.scrollBehavior = 'auto';
      drag.ul.style.cursor = 'grabbing';
      drag.ul.style.userSelect = 'none';
    }
    e.preventDefault();
    drag.ul.scrollLeft = drag.from - delta;
  }, true);
  addEventListener('pointerup', () => { dragged = !!drag?.on; release(); }, true);
  addEventListener('pointercancel', release, true);
  addEventListener('dragstart', (e) => { if (e.target.closest?.(DRAGGABLE)) e.preventDefault(); }, true);
  addEventListener('click', (e) => {
    if (dragged) { dragged = false; e.preventDefault(); e.stopPropagation(); return; }
    const arrow = e.target.closest?.('button[data-page]');
    const ul = arrow && row(arrow);
    if (!ul) return;
    const gutter = parseFloat(getComputedStyle(ul).paddingInlineStart) || 0;
    const still = document.documentElement.hasAttribute('data-reduce-motion') || matchMedia('(prefers-reduced-motion: reduce)').matches;
    ul.scrollBy({ left: Number(arrow.dataset.page) * (ul.clientWidth - gutter * 2), behavior: still ? 'auto' : 'smooth' });
  }, true);
})();"#;

/// The columns and rows a kind of shelf has at each width.
fn columns(kind: &str) -> &'static str {
    match kind {
        "square" => {
            "[--rows:1] [--row-gap:24px] [--xs-width:144px] [--cols-s:4] [--cols-m:5] [--cols-l:6] [--cols-xl:6]"
        }
        "tracks" => {
            "[--rows:4] [--row-gap:0px] [--xs-width:270px] [--cols-s:2] [--cols-m:3] [--cols-l:4] [--cols-xl:4]"
        }
        "video" => {
            "[--rows:1] [--row-gap:24px] [--xs-width:200px] [--cols-s:3] [--cols-m:4] [--cols-l:5] [--cols-xl:5]"
        }
        "circle" => {
            "[--rows:1] [--row-gap:24px] [--xs-width:118px] [--cols-s:6] [--cols-m:8] [--cols-l:10] [--cols-xl:10]"
        }
        "horizontal" => {
            "[--rows:2] [--row-gap:24px] [--xs-width:298px] [--cols-s:2] [--cols-m:3] [--cols-l:4] [--cols-xl:4]"
        }
        _ => {
            "[--rows:1] [--row-gap:24px] [--xs-width:298px] [--cols-s:2] [--cols-m:2] [--cols-l:3] [--cols-xl:3]"
        }
    }
}

#[component]
pub fn ShelfArrows() -> Element {
    rsx! {
        button {
            class: "{ARROW} left-1.5 focus-visible:opacity-100",
            "aria-label": tr("Previous Page"),
            "data-page": "-1",
            Icon { name: "ChevronLeft", size: 20 }
        }
        button {
            class: "{ARROW} right-1.5 focus-visible:opacity-100",
            "aria-label": tr("Next Page"),
            "data-page": "1",
            Icon { name: "ChevronRight", size: 20 }
        }
    }
}

/// A shelf's scrolling row with its arrows, around any list items.
#[component]
pub fn Scroller(
    kind: &'static str,
    #[props(default)] class: &'static str,
    children: Element,
) -> Element {
    let columns = columns(kind);
    rsx! {
        div { class: "group/shelf relative", "data-shelf-row": "true",
            ul { class: "{LIST} {columns} {class}", {children} }
            ShelfArrows {}
        }
    }
}

/// A shelf's title, a link with a chevron when there's a page behind it.
#[component]
pub fn ShelfTitle(
    #[props(into)] title: String,
    to: Option<Route>,
    /// Used instead of the shelf header classes.
    #[props(default = HEADER)]
    class: &'static str,
) -> Element {
    let nav = use_nav();
    rsx! {
        div { class,
            h2 { class: "type-title-2-emphasized",
                if let Some(to) = to {
                    a {
                        class: "group/title inline-flex cursor-pointer items-center gap-0.5",
                        tabindex: "0",
                        onclick: move |_| nav.go(to.clone()),
                        "{title}"
                        Icon { name: "ChevronRight", size: 18, class: "text-secondary group-hover/title:text-primary" }
                    }
                } else {
                    "{title}"
                }
            }
        }
    }
}

/// Songs in four rows: any one plays the whole shelf from there.
#[component]
pub fn TrackShelf(
    #[props(into)] title: String,
    to: Option<Route>,
    tracks: Vec<Track>,
    source: Source,
) -> Element {
    rsx! {
        section { class: SECTION, "aria-label": "{title}",
            ShelfTitle { title: title.clone(), to }
            Scroller { key: "{tracks.len()}", kind: "tracks",
                TrackCards { tracks, source }
            }
        }
    }
}

fn see_all(shelf: &Shelf) -> Option<Route> {
    shelf.see_all.clone().map(|link| Route::Browse {
        id: link.browse_id,
        params: link.params,
        title: shelf.title.clone(),
    })
}

/// A shelf as a grid of covers, three high, as the phone's "Listen again grid".
#[component]
pub fn GridShelf(shelf: Shelf) -> Element {
    rsx! {
        section { class: SECTION, "aria-label": "{shelf.title}",
            ShelfTitle { title: shelf.title.clone(), to: see_all(&shelf) }
            div { class: "group/shelf relative", "data-shelf-row": "true",
                ul { class: "speed-dial",
                    for (place, item) in shelf.items.clone().into_iter().enumerate() {
                        li { key: "{item.id}-{place}",
                            Tile { item }
                        }
                    }
                }
                ShelfArrows {}
            }
        }
    }
}

#[component]
pub fn ShelfRow(shelf: Shelf) -> Element {
    let addon = (shelf.items.first()).is_some_and(|item| item.id.starts_with(addons::MARK));
    use_context_provider(|| {
        PlaysRow(addon.then(|| {
            let source = actions::source(&shelf.title, SourceKind::Home, None);
            (Arc::new(actions::songs(&shelf.items)), source)
        }))
    });
    let to = see_all(&shelf);
    if shelf.layout == Layout::Tracks {
        let source = actions::source(&shelf.title, SourceKind::Home, None);
        let tracks = actions::songs(&shelf.items);
        return rsx! { TrackShelf { title: shelf.title, to, tracks, source } };
    }
    let kind = match shelf.layout {
        Layout::Video => "video",
        Layout::Circle => "circle",
        _ => "square",
    };
    rsx! {
        section { class: SECTION, "aria-label": "{shelf.title}",
            ShelfTitle { title: shelf.title.clone(), to }
            Scroller { key: "{shelf.items.len()}", kind,
                for (place, item) in shelf.items.clone().into_iter().enumerate() {
                    li { key: "{item.id}-{place}",
                        Card { item, layout: shelf.layout }
                    }
                }
            }
        }
    }
}
