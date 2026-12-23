//! Dragging the full-screen player down from the top closes it. It follows the pointer in
//! the page itself, since each frame is just a style change.

use dioxus::prelude::*;

use crate::panel::Panels;

const PULL: &str = r#"
// The player may not be in the page yet.
let root = null;
for (let frame = 0; frame < 60 && !(root = document.querySelector('.ciel-full-player')); frame++) {
  await new Promise(requestAnimationFrame);
}
if (!root) return;
root.dataset.pull = 'ready';
root.addEventListener('pointerdown', (down) => {
  if (down.button !== 0 || document.querySelector('[data-modal]')) return;
  const grab = down.target.closest('[data-fs-grabber]');
  const busy = down.target.closest('button, a, input, [role="slider"], [data-window-drag]');
  if (!grab && (down.clientY > 128 || busy)) return;
  const x = down.clientX, y = down.clientY;
  let lastY = y, lastAt = performance.now(), speed = 0, pulling = false;
  const settle = () => {
    root.style.transition = 'transform 0.32s var(--spring-soft), border-radius 0.32s ease-in-out';
    root.style.transform = 'translate3d(0, 0, 0)';
    root.style.borderRadius = '0px';
    setTimeout(() => { root.style.transition = root.style.transform = root.style.borderRadius = ''; }, 340);
  };
  const stop = () => {
    removeEventListener('pointermove', move);
    removeEventListener('pointerup', end);
    removeEventListener('pointercancel', end);
  };
  const move = (event) => {
    if (event.buttons === 0) { stop(); if (pulling) settle(); return; }
    const down = event.clientY - y;
    if (!pulling) {
      if (down <= 6 || (!grab && Math.abs(event.clientX - x) > down)) return;
      pulling = true;
      root.style.transition = 'none';
    }
    const now = performance.now();
    speed = (event.clientY - lastY) / Math.max(1, now - lastAt);
    lastY = event.clientY;
    lastAt = now;
    const far = Math.max(0, down), part = Math.min(1, far / 240);
    root.style.transform = 'translate3d(0, ' + (far * 0.55).toFixed(1) + 'px, 0) scale(' + (1 - part * 0.035).toFixed(4) + ')';
    root.style.borderRadius = (part * 24).toFixed(1) + 'px';
  };
  const end = (event) => {
    stop();
    if (!pulling) return;
    // The click that ends a drag does not count.
    root.addEventListener('click', (click) => click.stopPropagation(), { capture: true, once: true });
    const down = event.clientY - y;
    if (event.type === 'pointerup' && (down >= 64 || (down >= 28 && speed >= 0.35))) dioxus.send(true);
    else settle();
  };
  addEventListener('pointermove', move);
  addEventListener('pointerup', end);
  addEventListener('pointercancel', end);
});
await new Promise((gone) => new MutationObserver((_, watch) => {
  if (!root.isConnected) { watch.disconnect(); gone(); }
}).observe(document.body, { childList: true, subtree: true }));
"#;

pub fn use_pull_down() {
    let mut panels = use_context::<Panels>();
    use_future(move || async move {
        let mut pulled = document::eval(PULL);
        while pulled.recv::<bool>().await.is_ok() {
            panels.full.set(false);
        }
    });
}
