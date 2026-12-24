//! The card's looks, as the desktop app before this one drew its tray.

pub(super) const CSS: &str = r#"
* { box-sizing: border-box; user-select: none; -webkit-user-drag: none; }
html, body { margin: 0; padding: 0; background: transparent; overflow: hidden; }
body { font-family: 'DM Sans', system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif;
  color: rgba(255,255,255,.92); -webkit-font-smoothing: antialiased; }
button { font: inherit; }
.card { position: relative; width: 268px; border-radius: 16px; overflow: hidden; isolation: isolate;
  transform: translateZ(0); background: #18181c; border: 1px solid rgba(255,255,255,.14);
  box-shadow: inset 0 .5px 0 rgba(255,255,255,.22); }
.glow { position: absolute; inset: 0; width: 100%; height: 112px; object-fit: cover; opacity: .42;
  filter: blur(26px) saturate(1.75) brightness(.75); transform: scale(1.25); pointer-events: none;
  -webkit-mask-image: linear-gradient(180deg, rgba(0,0,0,.85) 0%, transparent 100%);
  mask-image: linear-gradient(180deg, rgba(0,0,0,.85) 0%, transparent 100%); }
.surface { position: relative; z-index: 1;
  background: linear-gradient(180deg, rgba(255,255,255,.06) 0%, rgba(255,255,255,.01) 45%, rgba(0,0,0,.1) 100%); }
.header { display: flex; align-items: center; gap: 10px; padding: 12px 12px 8px; }
.art-wrap { position: relative; width: 42px; height: 42px; padding: 0; border: 0; flex: none;
  border-radius: 8px; overflow: hidden; background: rgba(255,255,255,.08); display: grid;
  place-items: center; cursor: pointer; color: rgba(255,255,255,.55);
  box-shadow: inset 0 0 0 .5px rgba(255,255,255,.18), 0 4px 12px rgba(0,0,0,.35); }
.art-img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
.meta { min-width: 0; flex: 1; display: flex; flex-direction: column; align-items: flex-start; }
.title, .artist { border: 0; padding: 0; background: transparent; text-align: left; max-width: 100%;
  white-space: nowrap; overflow: hidden; text-overflow: ellipsis; cursor: pointer;
  text-underline-offset: 2px; transition: color .1s ease; }
.title { font-size: 13.5px; line-height: 18px; font-weight: 600; letter-spacing: -.01em;
  color: rgba(255,255,255,.94); }
.artist { margin-top: 1px; font-size: 12px; line-height: 16px; color: rgba(255,255,255,.62); }
.title:hover:not(:disabled) { color: #fff; text-decoration: underline; text-decoration-color: rgba(255,255,255,.45); }
.artist:hover:not(:disabled) { color: rgba(255,255,255,.9); text-decoration: underline; text-decoration-color: rgba(255,255,255,.35); }
.art-wrap:disabled, .title:disabled, .artist:disabled { cursor: default; }
.eq { display: flex; align-items: flex-end; gap: 2px; height: 14px; padding-right: 2px; flex: none; }
.eq span { width: 3px; height: 100%; border-radius: 999px; background: rgba(255,255,255,.92); transform-origin: bottom; }
@keyframes eq-bar-1 { 0% { transform: scaleY(.38); } 100% { transform: scaleY(1); } }
@keyframes eq-bar-2 { 0% { transform: scaleY(.78); } 100% { transform: scaleY(.28); } }
@keyframes eq-bar-3 { 0% { transform: scaleY(.52); } 100% { transform: scaleY(.95); } }
.eq:not(.paused) span:nth-child(1) { animation: eq-bar-1 520ms ease-in-out infinite alternate; }
.eq:not(.paused) span:nth-child(2) { animation: eq-bar-2 650ms ease-in-out infinite alternate; }
.eq:not(.paused) span:nth-child(3) { animation: eq-bar-3 780ms ease-in-out infinite alternate; }
.eq.paused span { opacity: .42; }
.eq.paused span:nth-child(1) { transform: scaleY(.38); }
.eq.paused span:nth-child(2) { transform: scaleY(.74); }
.eq.paused span:nth-child(3) { transform: scaleY(.5); }
.transport { display: flex; align-items: center; justify-content: space-between; padding: 4px 14px 10px; }
.icon-btn, .play-btn { position: relative; border: 0; padding: 0; border-radius: 999px; background: transparent;
  display: grid; place-items: center; cursor: pointer;
  transition: background-color .1s ease, color .1s ease; }
.icon-btn { width: 30px; height: 30px; color: rgba(255,255,255,.72); }
.play-btn { width: 36px; height: 36px; color: rgba(255,255,255,.94); }
.icon-btn:hover:not(:disabled), .play-btn:hover:not(:disabled) { background: rgba(255,255,255,.1); color: #fff; }
.icon-btn:disabled { opacity: .32; cursor: default; }
.play-btn:disabled { opacity: .35; cursor: default; }
.icon-btn.active { color: #fa586a; background: rgba(250,88,106,.14); }
.icon-btn.active:hover:not(:disabled) { background: rgba(250,88,106,.22); color: #ff6e7e; }
.mirrored { transform: scaleX(-1); }
.divider { height: 1px; margin: 0 10px; background: rgba(255,255,255,.09); }
.menu, .pl-list { padding: 5px 6px 6px; display: flex; flex-direction: column; gap: 1px; }
.menu-item { width: 100%; min-height: 32px; flex: none; border: 0; border-radius: 8px; padding: 4px 9px;
  background: transparent; color: rgba(255,255,255,.9); font-size: 13px; line-height: 18px; font-weight: 500;
  display: flex; align-items: center; gap: 9px; cursor: pointer; text-align: left;
  transition: background-color .1s ease, color .1s ease; }
.menu-item:hover { background: rgba(255,255,255,.1); color: #fff; }
.menu-item:active { background: rgba(255,255,255,.14); }
.menu-item:disabled { opacity: .35; cursor: default; pointer-events: none; }
.menu-item svg { width: 15px; height: 15px; flex: none; color: rgba(255,255,255,.72); }
.menu-item:hover svg { color: rgba(255,255,255,.96); }
.menu-item .badge { margin-left: auto; font-size: 11px; line-height: 14px; font-weight: 600; color: rgba(255,255,255,.5); }
.menu-item.muted-on .badge { color: #fa586a; }
.menu-item.liked-on svg, .menu-item.radio-on svg { color: #fa586a; filter: drop-shadow(0 0 6px rgba(250,88,106,.65)); }
.menu-item.liked-on:hover svg, .menu-item.radio-on:hover svg { color: #ff6e7e; filter: drop-shadow(0 0 7px rgba(255,110,126,.75)); }
.menu-item .chev { margin-left: auto; width: 14px; height: 14px; color: rgba(255,255,255,.42); }
.menu-item.danger:hover { background: rgba(255,69,58,.16); color: #ff6961; }
.menu-item.danger:hover svg { color: #ff6961; }
.menu-sep { height: 1px; margin: 4px; flex: none; background: rgba(255,255,255,.09); }
.pl-header { display: flex; align-items: center; gap: 6px; height: 40px; padding: 0 8px; border-bottom: 1px solid rgba(255,255,255,.09); }
.pl-back { width: 26px; height: 26px; padding: 0; border: 0; border-radius: 999px; background: transparent;
  color: rgba(255,255,255,.8); display: grid; place-items: center; cursor: pointer; flex: none; }
.pl-back:hover { background: rgba(255,255,255,.1); color: #fff; }
.pl-title { font-size: 13.5px; line-height: 18px; font-weight: 600; color: rgba(255,255,255,.94); }
.pl-list { max-height: 210px; overflow-y: auto; overscroll-behavior: contain; scrollbar-width: none; }
.pl-list::-webkit-scrollbar { display: none; }
.pl-empty { padding: 20px 12px; text-align: center; font-size: 12px; line-height: 16px; color: rgba(255,255,255,.56); }
.pl-row-name { min-width: 0; flex: 1; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.pl-row-done { margin-left: auto; font-size: 11px; line-height: 14px; font-weight: 600; color: #fa586a; flex: none; }
button:focus { outline: none; }
button:focus-visible { outline: 2px solid rgba(255,255,255,.92); outline-offset: 2px; box-shadow: 0 0 0 4px rgba(255,255,255,.16); }
"#;
