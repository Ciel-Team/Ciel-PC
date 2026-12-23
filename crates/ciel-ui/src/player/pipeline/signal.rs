//! The pulse moving down the five stages, and the popup's scrollbar.

pub const SCRIPT: &str = r#"
const find = () => document.querySelector('[data-pipeline-host]');
for (let i = 0; i < 60 && !find(); i++) await new Promise(r => requestAnimationFrame(r));
const host = find();
if (!host) return;
const canvas = host.querySelector('canvas');
const icons = [...host.querySelectorAll('[data-pipeline-icon]')];
const titles = [...host.querySelectorAll('[data-pipeline-title]')];
const CYCLE = 2400, RADIUS = 11.5, X = 28;
const still = matchMedia('(prefers-reduced-motion: reduce)').matches
  || document.documentElement.hasAttribute('data-reduce-motion');
const activation = (y, first, last, progress, alpha) => {
  if (alpha <= 0 || last <= first) return 0;
  let head = -1, strength = 0;
  if (progress <= 0.85) { head = first + (last - first) * progress / 0.85; strength = 1; }
  else if (progress <= 0.95) { head = last; strength = 1 - (progress - 0.85) / 0.1; }
  if (head < 0 || strength <= 0) return 0;
  const p = Math.max(0, Math.min(1, 1 - Math.abs(y - head) / 24));
  return (0.5 - 0.5 * Math.cos(p * Math.PI)) * alpha * strength;
};
const white = a => `rgba(255, 255, 255, ${a.toFixed(3)})`;
const centres = () => icons.map(el => {
  let top = 0;
  for (let cur = el; cur && cur !== host; cur = cur.offsetParent) top += cur.offsetTop;
  return top + el.offsetHeight / 2;
});
const draw = (ys, phase, alpha) => {
  const width = host.offsetWidth, height = host.offsetHeight, dpr = window.devicePixelRatio || 1;
  canvas.style.width = width + 'px';
  canvas.style.height = height + 'px';
  const w = Math.max(1, Math.round(width * dpr)), h = Math.max(1, Math.round(height * dpr));
  if (canvas.width !== w || canvas.height !== h) { canvas.width = w; canvas.height = h; }
  const ctx = canvas.getContext('2d');
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, width, height);
  if (!ys.length) return;
  const first = ys[0], last = ys[ys.length - 1];
  const line = (from, to, style, thick) => {
    ctx.strokeStyle = style; ctx.lineWidth = thick;
    ctx.beginPath(); ctx.moveTo(X, from); ctx.lineTo(X, to); ctx.stroke();
  };
  const dot = (y, r, style) => { ctx.fillStyle = style; ctx.beginPath(); ctx.arc(X, y, r, 0, Math.PI * 2); ctx.fill(); };
  const ring = (y, r, style, thick) => { ctx.strokeStyle = style; ctx.lineWidth = thick; ctx.beginPath(); ctx.arc(X, y, r, 0, Math.PI * 2); ctx.stroke(); };
  const segments = [];
  for (let i = 0; i < ys.length - 1; i++) {
    const start = ys[i] + RADIUS + 1.2, end = ys[i + 1] - RADIUS - 1.2;
    if (end <= start) continue;
    segments.push([start, end]);
    ctx.lineCap = 'round';
    line(start, end, white(0.08), 4.5);
    line(start, end, white(0.28), 2);
  }
  const strength = alpha * (phase <= 0.85 ? 1 : phase <= 0.95 ? Math.max(0, 1 - (phase - 0.85) / 0.1) : 0);
  if (strength > 0.005 && last > first) {
    const head = phase <= 0.85 ? first + (last - first) * Math.max(0, Math.min(1, phase / 0.85)) : last;
    const from = head - 38, to = head + 8;
    const brush = stops => {
      const g = ctx.createLinearGradient(X, from, X, to);
      stops.forEach(([at, a]) => g.addColorStop(at, white(a * strength)));
      return g;
    };
    const core = brush([[0, 0], [0.5, 0.45], [0.86, 0.98], [1, 0]]);
    const halo = brush([[0, 0], [0.6, 0.16], [0.88, 0.32], [1, 0]]);
    ctx.save();
    ctx.lineCap = 'butt';
    for (const [start, end] of segments) {
      const a = Math.max(start, from), b = Math.min(end, to);
      if (b <= a) continue;
      line(a, b, halo, 6);
      line(a, b, core, 2.25);
      if (head >= start && head <= end) {
        const glow = ctx.createRadialGradient(X, head, 0, X, head, 7);
        glow.addColorStop(0, white(0.38 * strength));
        glow.addColorStop(1, white(0));
        dot(head, 7, glow);
        dot(head, 1.75, white(0.98 * strength));
      }
    }
    ctx.restore();
  }
  for (const y of ys) {
    const act = activation(y, first, last, phase, alpha);
    const reach = RADIUS + 10 + 4 * act;
    const halo = ctx.createRadialGradient(X, y, 0, X, y, reach);
    halo.addColorStop(0, white(0.1 + 0.24 * act));
    halo.addColorStop(0.55, white(0.03 + 0.1 * act));
    halo.addColorStop(1, white(0));
    dot(y, reach, halo);
    if (act > 0.01) ring(y, RADIUS + 1.2, white(0.78 * act), 1.25);
    dot(y, RADIUS, '#131315');
    ring(y, RADIUS, white(0.35 + 0.55 * act), 1);
  }
};

// The scrollbar thumb, hidden until the pointer is near the edge or dragging.
const wrap = host.closest('[data-pipeline-wrap]');
const box = host.parentElement;
const track = wrap.querySelector('[data-pipeline-scrollbar-track]');
const thumb = track.firstElementChild;
let near = false, drag = null;
const metrics = () => {
  const most = Math.max(0, box.scrollHeight - box.clientHeight);
  const room = Math.max(0, box.clientHeight - 16);
  const tall = most > 0 && room > 0 ? Math.min(52, Math.max(28, Math.round(box.clientHeight / box.scrollHeight * room))) : 0;
  const top = most > 0 && room > tall ? Math.round(box.scrollTop / most * (room - tall)) : 0;
  return { most, room, tall, top };
};
const place = () => {
  const { tall, top } = metrics();
  thumb.style.height = tall + 'px';
  thumb.style.transform = `translate3d(0, ${top}px, 0)`;
  const show = tall > 0 && (near || drag);
  track.classList.toggle('opacity-100', !!show);
  track.classList.toggle('pointer-events-auto', !!show);
  track.classList.toggle('opacity-0', !show);
  track.classList.toggle('pointer-events-none', !show);
};
box.addEventListener('scroll', place, { passive: true });
wrap.addEventListener('pointermove', e => {
  near = wrap.getBoundingClientRect().right - e.clientX <= 48;
  if (drag) {
    const { most, room, tall } = metrics();
    if (room > tall) box.scrollTop = drag.top + (e.clientY - drag.y) / (room - tall) * most;
  }
  place();
});
wrap.addEventListener('pointerleave', () => { if (!drag) near = false; place(); });
track.addEventListener('pointerdown', e => {
  e.preventDefault();
  const { most, room, tall, top } = metrics();
  const at = e.clientY - track.getBoundingClientRect().top;
  if ((at < top || at > top + tall) && room > tall) box.scrollTop = Math.max(0, Math.min(1, (at - tall / 2) / (room - tall))) * most;
  track.setPointerCapture(e.pointerId);
  drag = { y: e.clientY, top: box.scrollTop };
  place();
});
for (const kind of ['pointerup', 'pointercancel']) track.addEventListener(kind, () => { drag = null; place(); });

let phase = 0, alpha = host.dataset.playing && !still ? 1 : 0, last = performance.now();
const frame = now => {
  if (!host.isConnected) return;
  const dt = Math.max(0, Math.min(100, now - last));
  last = now;
  if (host.dataset.playing && !still) { phase = (phase + dt / CYCLE) % 1; alpha = Math.min(1, alpha + dt / 450); }
  else alpha = Math.max(0, alpha - dt / 320);
  const ys = centres();
  draw(ys, phase, alpha);
  ys.forEach((y, i) => {
    const act = activation(y, ys[0], ys[ys.length - 1], phase, alpha);
    if (icons[i]) icons[i].style.opacity = 0.8 + 0.2 * act;
    if (titles[i]) titles[i].style.color = white(0.65 + 0.32 * act);
  });
  place();
  requestAnimationFrame(frame);
};
requestAnimationFrame(frame);
"#;
