//! Draws the shareable Replay picture on a canvas. It gets the text ready-made and
//! returns the image and its shape.

pub const DRAW: &str = r#"
const d = await dioxus.recv();
const wide = !!d.page && matchMedia('(min-width: 768px)').matches;
const load = (url) => new Promise((resolve) => {
  const image = new Image();
  image.crossOrigin = 'anonymous';
  image.referrerPolicy = 'no-referrer';
  const finish = (value) => { clearTimeout(timer); image.onload = image.onerror = null; resolve(value); };
  const timer = setTimeout(() => finish(null), 5000);
  image.onload = () => finish(image);
  image.onerror = () => finish(null);
  image.src = url;
});
const urls = [...new Set([d.lead, ...[...d.songs, ...d.artists, ...d.albums].map((r) => r.artwork)].filter(Boolean))];
const images = new Map(await Promise.all(urls.map(async (url) => [url, await load(url)])));
const canvas = document.createElement('canvas');
const width = wide ? 1920 : 1080, height = wide ? 1080 : 1920;
canvas.width = width; canvas.height = height;
const ctx = canvas.getContext('2d');
let colors = [[260, .61, .28], [355, .55, .64], [203, .47, .25], [25, 1, .74]];
const lead = images.get(d.lead);
if (lead) {
  const hsl = (r, g, b) => {
    r /= 255; g /= 255; b /= 255;
    const max = Math.max(r, g, b), min = Math.min(r, g, b), x = max - min, l = (max + min) / 2;
    if (!x) return [0, 0, l];
    const h = max === r ? (g - b) / x + (g < b ? 6 : 0) : max === g ? (b - r) / x + 2 : (r - g) / x + 4;
    return [h * 60, x / (1 - Math.abs(2 * l - 1)), l];
  };
  const close = (a, b) => { const gap = Math.abs(a[0] - b[0]); return Math.min(gap, 360 - gap) < 15 && Math.abs(a[2] - b[2]) < .12; };
  const sample = document.createElement('canvas'); sample.width = sample.height = 32;
  const paint = sample.getContext('2d', { willReadFrequently: true });
  paint.drawImage(lead, 0, 0, 32, 32);
  const data = paint.getImageData(0, 0, 32, 32).data;
  const buckets = new Map();
  for (let i = 0; i < data.length; i += 4) {
    const rgb = [0, 1, 2].map((c) => Math.round(data[i + c] / 16) * 16);
    const key = rgb.join(',');
    const bucket = buckets.get(key);
    if (bucket) bucket.count++; else buckets.set(key, { rgb, count: 1 });
  }
  const ranked = [...buckets.values()].sort((a, b) => b.count - a.count).map(({ rgb }) => hsl(...rgb));
  const lively = ranked.filter(([, s, l]) => s > .15 && l > .12 && l < .88);
  const distinct = [];
  for (const color of lively.length ? lively : ranked) {
    if (!distinct.some((other) => close(color, other))) distinct.push(color);
    if (distinct.length === 4) break;
  }
  const first = [...distinct];
  for (let step = 1; distinct.length < 4; step++) {
    const [h, s, l] = first[(step - 1) % first.length];
    distinct.push([(h + 24 * step) % 360, s, Math.min(.7, Math.max(.2, l + .12 * step))]);
  }
  colors = distinct;
}
const shade = ([h, s, l], alpha = 1) => `hsl(${(h + d.hue) % 360} ${s * 100}% ${l * 100}% / ${alpha})`;
ctx.fillStyle = shade([colors[0][0], colors[0][1], .10]); ctx.fillRect(0, 0, width, height);
[[.2, .16], [.84, .22], [.76, .66], [.18, .78]].forEach(([x, y], i) => {
  const glow = ctx.createRadialGradient(x * width, y * height, 0, x * width, y * height, 1026);
  glow.addColorStop(0, shade(colors[i], .82)); glow.addColorStop(1, shade(colors[i], 0));
  ctx.fillStyle = glow; ctx.fillRect(0, 0, width, height);
});
const layer = ctx.createLinearGradient(0, 0, 0, height);
layer.addColorStop(0, '#0008'); layer.addColorStop(.42, '#0005'); layer.addColorStop(1, '#000c');
ctx.fillStyle = layer; ctx.fillRect(0, 0, width, height);

const font = (size, bold) => `${bold ? 'bold ' : ''}${size}px sans-serif`;
const text = (value, x, y, size, color = '#fff', bold = false) => {
  ctx.font = font(size, bold); ctx.fillStyle = color; ctx.fillText(value, x, y);
};
const fit = (value, room, size, bold = false) => {
  ctx.font = font(size, bold);
  if (ctx.measureText(value).width <= room) return value;
  let s = value;
  while (s && ctx.measureText(s + '…').width > room) s = s.slice(0, -1);
  return s + '…';
};
const art = (url, title, x, y, size, circle = false) => {
  ctx.save(); ctx.beginPath();
  if (circle) ctx.arc(x + size / 2, y + size / 2, size / 2, 0, Math.PI * 2);
  else ctx.roundRect(x, y, size, size, 10);
  ctx.clip();
  const image = url ? images.get(url) : null;
  if (image) {
    const side = Math.min(image.naturalWidth, image.naturalHeight);
    ctx.drawImage(image, (image.naturalWidth - side) / 2, (image.naturalHeight - side) / 2, side, side, x, y, size, size);
  } else {
    ctx.fillStyle = '#ffffff26'; ctx.fillRect(x, y, size, size);
    text(title.slice(0, 1).toUpperCase(), x + size * .32, y + size * .68, size * .45, '#fff', true);
  }
  ctx.restore();
};
const done = () => ({ url: canvas.toDataURL('image/png'), wide });
const ranks = { songs: ['TOP SONGS', d.songs], artists: ['TOP ARTISTS', d.artists], albums: ['TOP ALBUMS', d.albums] };
const chosen = ranks[d.page];
const round = d.page === 'artists';
if (wide) {
  text(d.title, 80, 100, 42, '#fff', true);
  ctx.textAlign = 'right'; text('Ciel', 1840, 100, 42, '#fff', true); ctx.textAlign = 'left';
  text(d.holder, 80, 150, 26, '#ffffff99');
  if (chosen) {
    const [heading, rows] = chosen;
    text(heading, 80, 210, 28, '#ffffffb3', true);
    const first = rows[0];
    if (first) {
      art(first.artwork, first.title, 80, 240, 490, round);
      text(fit(first.title, 1100, 62, true), 630, 330, 62, '#fff', true);
      if (first.subtitle) text(fit(first.subtitle, 1100, 34), 630, 382, 34, '#ffffffb3');
      text(first.time, 630, 430, 30, '#ffffff99');
    }
    rows.slice(1).forEach((row, i) => {
      const y = 490 + i * 112;
      text(String(i + 2), 630, y + 48, 32, '#ffffff99', true);
      art(row.artwork, row.title, 686, y, 80, round);
      text(fit(row.title, 780, 36, true), 800, y + 38, 36, '#fff', true);
      text(row.time, 800, y + 74, 26, '#ffffff99');
    });
  } else if (d.page === 'habits') {
    text('LISTENING SHAPE', 80, 235, 36, '#ffffffb3', true);
    d.shape.forEach(([label, value], i) => {
      const x = 80 + (i % 3) * 600, y = 360 + Math.floor(i / 3) * 260;
      text(value, x, y, 64, '#fff', true);
      text(label, x, y + 48, 30, '#ffffff99');
    });
  } else {
    text(d.minutes, 80, 320, 110, '#fff', true);
    text('MINUTES OF MUSIC', 80, 370, 28, '#ffffffb3', true);
    text(d.counts, 80, 420, 30, '#ffffff99');
    Object.values(ranks).forEach(([heading, rows], col) => {
      const x = 80 + col * 600;
      text(heading, x, 520, 28, '#ffffffb3', true);
      rows.slice(0, 4).forEach((row, i) => {
        const y = 552 + i * 100;
        art(row.artwork, row.title, x, y, 76, col === 1);
        text(fit(row.title, 440, 32, true), x + 96, y + 34, 32, '#fff', true);
        text(row.time, x + 96, y + 66, 24, '#ffffff99');
      });
    });
  }
  text('COUNTED ON DEVICE WITH CIEL', 80, 1030, 24, '#ffffff73', true);
  return done();
}
text(d.title, 72, 132, 46, '#fff', true);
ctx.textAlign = 'right'; text('Ciel', 1008, 132, 46, '#ffffffe6', true); ctx.textAlign = 'left';
text(` ${d.holder}`.toUpperCase(), 72, 182, 24, '#ffffff8c', true);
if (!d.page) {
  text(d.minutes, 72, 420, 148, '#fff', true);
  text('MINUTES OF MUSIC', 72, 476, 30, '#ffffffb3', true);
  text(d.counts, 72, 532, 30, '#ffffff99');
  text('TOP SONGS', 72, 620, 28, '#ffffffb3', true);
  text('TOP ARTISTS', 558, 620, 28, '#ffffffb3', true);
  [d.songs, d.artists].forEach((rows, col) => rows.forEach((row, i) => {
    const x = col ? 558 : 72, y = 674 + i * 116;
    text(String(i + 1), x, y + 57, 34, i ? '#ffffff73' : '#fa2d48', true);
    art(row.artwork, row.title, x + 44, y, 84, col === 1);
    text(fit(row.title, 310, 30, true), x + 148, y + 36, 30, '#fff', true);
    text(fit(row.time, 310, 25), x + 148, y + 72, 25, '#ffffff99');
  }));
  if (d.albums.length) {
    text('TOP ALBUMS', 72, 1300, 28, '#ffffffb3', true);
    d.albums.forEach((row, i) => {
      const x = 72 + i * 368;
      art(row.artwork, row.title, x, 1340, 200);
      text(fit(row.title, 200, 25, true), x, 1578, 25, '#fff', true);
      text(fit(row.subtitle ?? row.time, 200, 22), x, 1610, 22, '#ffffff8c');
    });
  }
} else {
  let x = 72, y = 388;
  for (const [i, run] of d.headline.entries()) for (const word of run.match(/\S+\s*|\s+/g) ?? []) {
    ctx.font = font(88, i === 1);
    const room = ctx.measureText(word).width;
    if (x > 72 && x + room > 1008) { x = 72; y += 108; }
    ctx.fillStyle = i === 1 ? '#fff' : '#ffffff9e'; ctx.fillText(word, x, y); x += room;
  }
  const top = y + 80;
  if (d.page === 'intro' || d.page === 'minutes') {
    const square = [...new Set(d.songs.map((r) => r.artwork).filter(Boolean))].slice(0, 3);
    const faces = [...new Set(d.artists.map((r) => r.artwork).filter(Boolean))].filter((u) => !square.includes(u)).slice(0, 3);
    square.forEach((url, i) => {
      const [fx, fy, size] = [[.22, .30, 500], [.02, .06, 260], [.66, 0, 215]][i];
      art(url, '', 72 + 936 * fx, top + 900 * fy, size);
    });
    faces.forEach((url, i) => {
      const [fx, fy, size] = [[0, .62, 185], [.72, .32, 225], [.46, .76, 200]][i];
      art(url, '', 72 + 936 * fx, top + 900 * fy, size, true);
    });
  } else if (chosen) {
    const rows = chosen[1];
    const first = rows[0];
    if (first) {
      art(first.artwork, first.title, 72, top, 348, round);
      text(fit(first.title, 570, 78, true), 468, top + 86, 78, '#fff', true);
      if (first.subtitle) text(fit(first.subtitle, 570, 50), 468, top + 148, 50, '#ffffffb3');
      text(first.time, 468, top + 210, 44, '#ffffff8c');
    }
    rows.slice(1).forEach((row, i) => {
      const at = top + 438 + i * 148;
      text(String(i + 2), 72, at + 72, 44, '#ffffff73', true);
      art(row.artwork, row.title, 134, at, 108, round);
      text(fit(row.title, 580, 48, true), 270, at + 72, 48, '#fff', true);
      text(row.time, 850, at + 72, 38, '#ffffff80');
    });
  } else {
    d.facts.forEach(([label, value], i) => {
      text(label, 72, top + 70 + i * 110, 42, '#ffffff99');
      text(fit(value, 600, 52, true), 390, top + 70 + i * 110, 52, '#fff', true);
    });
  }
}
text('COUNTED ON DEVICE WITH CIEL', 72, 1856, 24, '#ffffff73', true);
return done();
"#;
