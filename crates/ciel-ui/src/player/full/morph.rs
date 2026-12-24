//! Animates the full-screen player growing from the player bar and shrinking back, with
//! the cover moving to and from the thumbnail. Also eases the player into the shape of a
//! Canvas and back, and aside for the lyrics or Up Next.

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
  // A tall film gets its own shape. The way back waits, so that one Canvas can follow
  // another without the cover jumping in between.
  const reshape = (player, tall) => {
    player.tall = tall;
    player.leaving = 0;
    const set = () => player.toggleAttribute('data-canvas', tall);
    if (still() || !document.startViewTransition) return set();
    player.setAttribute('data-shaping', '');
    document.startViewTransition(set).finished.finally(() => player.removeAttribute('data-shaping'));
  };
  const shape = () => {
    const player = document.querySelector('.ciel-full-player');
    if (!player) return;
    const tall = !!player.querySelector('video[data-tall]');
    if (tall) player.leaving = clearTimeout(player.leaving);
    if (tall === !!player.tall) return;
    if (tall) reshape(player, true);
    else player.leaving ||= setTimeout(() => reshape(player, false), 1500);
  };
  // Lyrics or Up Next opening or closing: the cover and controls glide to their new places
  // instead of jumping. Where they were is read as the press or key arrives, before
  // anything has changed.
  let before = null, gliding = [];
  const parts = player => ['[data-fs-art-slot]', '[data-fs-player] > :last-child', '[data-fs-side]']
    .map(one => player.querySelector(one));
  const remember = () => {
    const player = document.querySelector('.ciel-full-player');
    before = player && parts(player).map(one => one?.getBoundingClientRect());
  };
  addEventListener('click', remember, true);
  addEventListener('keydown', remember, true);
  const glide = () => {
    const player = document.querySelector('.ciel-full-player');
    const was = before;
    before = null;
    if (!player || !was) return;
    gliding.splice(0).forEach(a => a.cancel());
    const [art, controls, side] = parts(player);
    // A panel on its way out stays where it was and takes no room.
    if (side?.hasAttribute('data-leaving') && was[2]) {
      const { left, top, width, height } = was[2];
      Object.assign(side.style, { position: 'absolute', left: `${left}px`, top: `${top}px`, width: `${width}px`, height: `${height}px` });
    } else if (side) side.style.cssText = '';
    if (still()) return;
    [art, controls].forEach((one, at) => {
      const from = was[at], to = one?.getBoundingClientRect();
      if (!to?.width) return;
      // The cover changes size as it moves; the controls only move.
      const size = at === 0 && from?.width ? ` scale(${from.width / to.width}, ${from.height / to.height})` : '';
      const frames = from?.width
        ? [{ transformOrigin: '0 0', transform: `translate(${from.left - to.left}px, ${from.top - to.top}px)${size}` }, { transformOrigin: '0 0', transform: 'none' }]
        : [{ opacity: 0 }, { opacity: 1 }];
      gliding.push(one.animate(frames, { duration: 500, easing: 'ease-in-out' }));
    });
  };
  new MutationObserver(records => {
    let moved = false;
    for (const record of records) {
      if (record.type === 'attributes') {
        if (record.attributeName === 'data-lyrics' || record.attributeName === 'data-leaving') moved = true;
        if (record.attributeName !== 'data-closing') continue;
        record.target.hasAttribute('data-closing') ? shrink(record.target) : grow(record.target);
        continue;
      }
      for (const node of record.addedNodes) {
        if (node.nodeType !== 1) continue;
        const root = node.matches('.ciel-full-player') ? node : node.querySelector('.ciel-full-player');
        if (root) grow(root);
      }
    }
    shape();
    if (moved) glide();
  }).observe(document.documentElement, { subtree: true, childList: true, attributes: true, attributeFilter: ['data-closing', 'data-tall', 'data-lyrics', 'data-leaving'] });
})();
"#;
