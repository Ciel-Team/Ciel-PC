//! The full-screen queue's scrollbar: a pill shown only near the right edge or while
//! dragging.

use dioxus::prelude::*;

/// Sizes and places the pill, shows it, and drags it.
pub const SCRIPT: &str = r#"
(() => {
  let drag = null;
  const parts = area => ['queue-scroll', 'scrollbar-track', 'scrollbar-thumb']
    .map(name => area.querySelector('[data-fs-' + name + ']'));
  const sync = area => {
    const [scroller, track, thumb] = parts(area);
    const max = scroller.scrollHeight - scroller.clientHeight;
    const height = Math.max(28, Math.min(track.clientHeight,
      scroller.clientHeight / scroller.scrollHeight * track.clientHeight));
    const done = max > 0 ? Math.max(0, Math.min(1, scroller.scrollTop / max)) : 0;
    thumb.style.height = height + 'px';
    thumb.style.transform = `translate3d(0, ${done * (track.clientHeight - height)}px, 0)`;
    return max > 1;
  };
  const show = (area, on) => {
    const track = parts(area)[1];
    track.classList.toggle('pointer-events-auto', on);
    track.classList.toggle('opacity-100', on);
    track.classList.toggle('pointer-events-none', !on);
    track.classList.toggle('opacity-0', !on);
  };
  const held = (thumb, on) => {
    thumb.classList.toggle('w-1.5', on);
    thumb.classList.toggle('bg-white/65', on);
    thumb.classList.toggle('w-1', !on);
    thumb.classList.toggle('bg-white/30', !on);
  };
  addEventListener('pointermove', e => {
    if (drag) {
      drag.scroller.scrollTop = drag.top + (e.clientY - drag.y) / drag.range * drag.max;
      return;
    }
    for (const area of document.querySelectorAll('[data-pill-area]')) {
      const r = area.getBoundingClientRect();
      const near = e.clientX <= r.right && r.right - e.clientX <= 48 && e.clientY >= r.top && e.clientY <= r.bottom;
      show(area, sync(area) && near);
    }
  });
  addEventListener('scroll', e => {
    const area = e.target.closest?.('[data-pill-area]');
    if (area) sync(area);
  }, true);
  addEventListener('pointerdown', e => {
    const track = e.target.closest?.('[data-fs-scrollbar-track]');
    if (!track || e.button !== 0) return;
    const [scroller, , thumb] = parts(track.closest('[data-pill-area]'));
    const max = scroller.scrollHeight - scroller.clientHeight;
    const range = track.clientHeight - thumb.offsetHeight;
    if (max <= 0 || range <= 0) return;
    e.preventDefault();
    if (!e.target.closest('[data-fs-scrollbar-thumb]')) {
      const to = e.clientY - track.getBoundingClientRect().top - thumb.offsetHeight / 2;
      scroller.scrollTop = Math.max(0, Math.min(range, to)) / range * max;
    }
    drag = { scroller, thumb, y: e.clientY, top: scroller.scrollTop, max, range };
    held(thumb, true);
  }, true);
  const drop = () => {
    if (drag) held(drag.thumb, false);
    drag = null;
  };
  addEventListener('pointerup', drop);
  addEventListener('pointercancel', drop);
})();
"#;

#[component]
pub fn PillScrollArea(children: Element) -> Element {
    rsx! {
        div { class: "relative min-h-0 flex-1", "data-pill-area": "true",
            div { class: "h-full overflow-y-auto overscroll-contain px-2.5 pb-[120px] [scrollbar-width:none] [&::-webkit-scrollbar]:hidden",
                "data-fs-queue-scroll": "true",
                {children}
            }
            div { class: "group/sb absolute top-1 right-0.5 bottom-10 z-2 flex w-3.5 justify-end pr-0.5 transition-opacity duration-180 ease-in-out pointer-events-none opacity-0",
                "data-fs-scrollbar-track": "true",
                "aria-hidden": "true",
                div { class: "rounded-pill will-change-transform transition-[width,background-color] duration-150 ease-in-out w-1 bg-white/30 group-hover/sb:w-1.5 group-hover/sb:bg-white/55",
                    "data-fs-scrollbar-thumb": "true",
                }
            }
        }
    }
}
