//! Styles for the lyric lines, matching version 2's lyrics library: compact in the panel,
//! large in full screen.

pub const CSS: &str = r#"
.am-root { --am-primary: #fff; --am-secondary: color-mix(in srgb, var(--am-primary), transparent 45%); }
:root[data-theme=light] .am-root:not([data-full]):not(:has(video[data-ready])) { --am-primary: #222225; --am-secondary: #b8b8bc; }
.am-lyrics { flex: 1; min-height: 0; overflow-y: auto; overscroll-behavior: contain; scrollbar-width: none; user-select: none;
  padding: 60px 14px 160px; scroll-padding-top: 18%; font-size: 28px; line-height: 1.2; font-weight: 700;
  font-family: 'Ciel SF Pro Display', 'DM Sans', system-ui, sans-serif; -webkit-font-smoothing: antialiased; }
.am-line { display: block; width: 100%; text-align: start; font: inherit; padding: 0 10px; margin-bottom: 20px; opacity: .8;
  color: var(--am-secondary); filter: blur(.07em); cursor: pointer; text-rendering: optimizeLegibility;
  transition: opacity .7s ease, transform .4s cubic-bezier(.41, 0, .12, .99), filter .7s ease; }
.am-line[data-right] { text-align: end; padding-inline-start: max(10px, 15%); }
.am-box { display: block; overflow-wrap: break-word; transform-origin: 0; transform: scale(.98); transition: transform .7s; }
.am-line[data-right] .am-box { transform-origin: 100%; }
.am-line[data-step="0"] { opacity: 1; color: var(--am-primary); filter: none; }
.am-line[data-step="0"] .am-box { transform: none; }
.am-line[data-step="-1"] { filter: blur(.035em); }
.am-line[data-step="1"], .am-line[data-step="2"] { filter: blur(.028em); }
.am-line[data-step="2"], .am-line[data-step="-2"] { opacity: .7; }
.am-line[data-step="3"] { opacity: .58; filter: blur(.05em); }
.am-line[data-step="-3"] { opacity: .58; }
.am-line[data-step="far"] { opacity: .46; }
.am-line:hover { filter: none; }
.am-lyrics[data-free] .am-line { opacity: .8; filter: none; transition: none; }
.am-lyrics[data-plain] .am-line { opacity: 1; color: var(--am-primary); filter: none; cursor: default; }
.am-lyrics[data-plain] .am-box { transform: none; }
:root[data-theme=light] .am-root:not([data-full]) .am-line { opacity: 1; }
.am-word { display: inline-block; white-space: pre; }
.am-syl { color: transparent; -webkit-background-clip: text; background-clip: text; background-size: 220% 100%;
  background-position: 100% 0; background-image: linear-gradient(90deg, var(--am-primary) 45%, var(--am-secondary) 55%);
  animation: am-sweep linear forwards; }
.am-backing { display: none; font-size: .857em; line-height: 1.22; color: color-mix(in srgb, var(--am-secondary) 80%, transparent); }
.am-line[data-step="0"] .am-backing, .am-lyrics[data-plain] .am-backing { display: block; }
.am-under { display: block; font-size: .6em; line-height: 1.3; padding-top: .2em; }
.am-gap { display: flex; align-items: center; height: 0; overflow: hidden; padding: 0 10px; transition: height .28s; }
.am-gap[data-step="0"] { height: 56px; margin-bottom: 20px; }
.am-dot { width: .4em; height: .4em; margin: 0 .08em; border-radius: 50%; background: var(--am-primary); opacity: .25;
  animation: am-dot linear forwards; }
.am-lyrics[data-full] { padding: 60px 0 40%; scroll-padding-top: 30%; font-size: var(--ciel-lyric-size, 34px); }
.am-lyrics[data-full] .am-line { padding: 0; margin-bottom: calc(var(--ciel-lyric-size, 34px) * .7); }
.am-lyrics[data-full] .am-gap { padding: 0; }
:root[data-reduce-motion] :is(.am-line, .am-box) { transition: none; }
@keyframes am-sweep { from { background-position: 100% 0; } to { background-position: 0 0; } }
@keyframes am-dot { to { opacity: 1; } }
"#;
