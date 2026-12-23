//! Animates the full-screen player growing from the player bar and shrinking back, with
//! the cover moving to and from the thumbnail.

/// Watches for the player opening or closing. Runs before the first frame, so it never
/// flashes full size.
pub const SCRIPT: &str = r#"
(() => {
  const open = 'inset(0px 0px 0px 0px round 0px)';
  const identity = 'translate3d(0px, 0px, 0px) scale(1, 1)';
  const curve = 'cubic-bezier(.42,0,.58,1)';
  const still = () => document.documentElement.hasAttribute('data-reduce-motion')
    || matchMedia('(prefers-reduced-motion: reduce)').matches;
  const spring = () => getComputedStyle(document.documentElement).getPropertyValue('--motion-ease').trim() || curve;
  const pillClip = () => {
    const r = document.querySelector('[data-player-pill]')?.getBoundingClientRect();
    if (!r || !r.width || !r.height) return 'inset(calc(100% - 76px) 20px 20px 20px round 28px)';
    return `inset(${Math.max(0, r.top)}px ${Math.max(0, innerWidth - r.right)}px ${Math.max(0, innerHeight - r.bottom)}px `
      + `${Math.max(0, r.left)}px round ${Math.round(r.height / 2)}px)`;
  };
  // Places the cover directly over the pill's thumbnail.
  const artFlip = root => {
    const from = document.querySelector('[data-pill-artwork]')?.getBoundingClientRect();
    const to = root.querySelector('[data-fs-art-slot]')?.getBoundingClientRect();
    if (!from || !to || !from.width || !to.width) return null;
    const scale = root.querySelector('[data-full-art]')?.classList.contains('scale-92') ? 0.92 : 1;
    const dx = from.left + from.width / 2 - (to.left + to.width / 2);
    const dy = from.top + from.height / 2 - (to.top + to.height / 2);
    return `translate3d(${dx.toFixed(2)}px, ${dy.toFixed(2)}px, 0) `
      + `scale(${(from.width / (to.width * scale)).toFixed(4)}, ${(from.height / (to.height * scale)).toFixed(4)})`;
  };
  const settle = root => {
    const fly = root.querySelector('[data-fs-art-fly]');
    for (const el of [root, fly]) el?.getAnimations().forEach(a => a.cancel());
    return fly;
  };
  const grow = root => {
    const fly = settle(root);
    if (still()) return;
    root.animate([{ clipPath: pillClip() }, { clipPath: open }], { duration: 420, easing: curve });
    const from = fly && artFlip(root);
    if (from) fly.animate([{ transform: from }, { transform: identity }], { duration: 520, easing: spring() });
  };
  const shrink = root => {
    const fly = settle(root);
    if (still()) return;
    root.animate([{ clipPath: open }, { clipPath: pillClip() }], { duration: 360, easing: curve, fill: 'forwards' });
    root.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 140, delay: 280, easing: 'ease-in-out', fill: 'forwards' });
    const to = fly && artFlip(root);
    if (to) fly.animate([{ transform: identity }, { transform: to }], { duration: 360, easing: spring(), fill: 'forwards' });
  };
  new MutationObserver(records => {
    for (const record of records) {
      if (record.type === 'attributes') {
        record.target.hasAttribute('data-closing') ? shrink(record.target) : grow(record.target);
        continue;
      }
      for (const node of record.addedNodes) {
        if (node.nodeType !== 1) continue;
        const root = node.matches('.ciel-full-player') ? node : node.querySelector('.ciel-full-player');
        if (root) grow(root);
      }
    }
  }).observe(document.documentElement, { subtree: true, childList: true, attributes: true, attributeFilter: ['data-closing'] });
})();
"#;
