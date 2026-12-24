//! The Glassy style outside the full-screen player: the same glass on filled round buttons
//! and pills, the player bar, the account icon and grouped cards. Unlayered, so it wins
//! over the copied utility classes it restyles.

pub const CSS: &str = r#"
[data-glass] { --glass-shine: rgb(255 255 255 / .22); --glass-edge: rgb(255 255 255 / .18); --glass-fill: rgb(255 255 255 / .12); --glass-bar: rgb(40 40 46 / .38); }
[data-glass][data-theme=light] { --glass-shine: rgb(255 255 255 / .8); --glass-edge: rgb(0 0 0 / .08); --glass-fill: rgb(255 255 255 / .55); --glass-bar: rgb(255 255 255 / .42); }
[data-glass] :is(button, a, span):is(.rounded-full, .rounded-pill):is(.bg-quinary, .bg-quaternary, .bg-pill-bg, .bg-key-bg, .bg-thin-material, [class*='glass-overlay-bg']):not(:focus-visible),
[data-glass] .ciel-account-icon > *,
[data-glass] .ciel-settings-group { box-shadow: inset 0 1px 0 var(--glass-shine), inset 0 0 0 1px var(--glass-edge); }
[data-glass] :is(button, a, span):is(.rounded-full, .rounded-pill):is(.bg-quinary, .bg-quaternary):not(:hover) { background-color: var(--glass-fill); }
[data-glass]:not([data-reduce-blur]) :is(button, a, span):is(.rounded-full, .rounded-pill):is(.bg-quinary, .bg-quaternary, .bg-pill-bg, [class*='glass-overlay-bg']),
[data-glass]:not([data-reduce-blur]) .ciel-account-icon > * { -webkit-backdrop-filter: blur(18px) saturate(1.5); backdrop-filter: blur(18px) saturate(1.5); }
/* A blurred field would otherwise paint over its own magnifying glass. */
.ciel-scroll-search form > .pointer-events-none { z-index: 1; }
#scrollable-page[data-desktop] div.ciel-scroll-search.ciel-in-page { margin-top: 0; padding-inline: 0; }
/* Glassy is the choice here, as on the player bar: it holds with the system's transparency off. */
[data-glass] .ciel-scroll-search[data-variant=default][data-floating=true] input[type=search] { background-color: var(--glass-bar); border-color: transparent; box-shadow: inset 0 1px 0 var(--glass-shine), inset 0 0 0 1px var(--glass-edge), 0 10px 40px var(--glassMaterialShadowColor); }
[data-glass]:not([data-reduce-blur]) .ciel-scroll-search[data-variant=default][data-floating=true] input[type=search] { -webkit-backdrop-filter: blur(30px) saturate(2.4); backdrop-filter: blur(30px) saturate(2.4); }
[data-glass] .glass-pill.rounded-pill { background-color: var(--glass-bar); box-shadow: inset 0 1px 0 var(--glass-shine), inset 0 0 0 1px var(--glass-edge), 0 10px 40px var(--glassMaterialShadowColor); }
[data-glass]:not([data-reduce-blur]) .glass-pill.rounded-pill { -webkit-backdrop-filter: blur(30px) saturate(2.4); backdrop-filter: blur(30px) saturate(2.4); }
/* The pill on the full player's cover: the bar's glass, dark in either theme as its words are white. */
[data-glass] .ciel-best-part { background-color: rgb(40 40 46 / .38); box-shadow: inset 0 1px 0 rgb(255 255 255 / .35), inset 0 0 0 1px rgb(255 255 255 / .22), 0 8px 24px rgb(0 0 0 / .3); text-shadow: 0 1px 3px rgb(0 0 0 / .55); }
[data-glass]:not([data-reduce-blur]) .ciel-best-part { -webkit-backdrop-filter: blur(20px) saturate(2.4); backdrop-filter: blur(20px) saturate(2.4); }
"#;
