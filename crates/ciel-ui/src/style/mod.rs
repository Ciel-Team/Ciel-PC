//! The app's styles: version 2's stylesheets with fonts and pictures embedded, so nothing
//! is loaded from outside.

mod compiled;
mod glass;

pub use compiled::MINI;
mod lyrics;
mod utilities;

use std::sync::LazyLock;

use base64::{Engine, engine::general_purpose::STANDARD};

fn data(kind: &str, bytes: &[u8]) -> String {
    format!("data:{kind};base64,{}", STANDARD.encode(bytes))
}

/// The sidebar logo on dark backgrounds.
pub static LOGO: LazyLock<String> = LazyLock::new(|| {
    data(
        "image/svg+xml",
        include_bytes!("../../assets/brand/waves-white-transparent.svg"),
    )
});

/// Appearance -> Tint icons, for every window that shows icons.
pub const TINT: &str = r#"
/* Appearance -> Tint icons. Off, icons are monochrome; a switch that is on still says so in colour. */
:root:not([data-tint-icons]) .text-key svg[data-symbol] { color: var(--systemPrimary); }
:root[data-tint-icons] svg[data-symbol] { color: var(--keyColor, var(--ciel-key)); }
:root[data-tint-icons=picture] svg[data-symbol] { fill: url(#ciel-tint); }
:root[data-tint-icons=picture] svg[data-symbol] path[stroke=currentColor]:not(mask path) { stroke: url(#ciel-tint); }
:root[data-tint-icons] [data-tinted] { background-color: transparent !important; color: var(--keyColor, var(--ciel-key)); }
:root[data-tint-icons=picture] [data-tinted] svg { fill: url(#ciel-tint); }
/* On an accent fill, or where an icon is white over artwork or a colour, a tinted one would vanish. */
:root[data-tint-icons] :is(.bg-key, .bg-key-bg, .ciel-switch-on, .home-chips button[aria-pressed=true], .text-white) svg[data-symbol] { color: inherit; fill: currentColor; }
:root[data-tint-icons] svg[data-symbol].text-white { color: #fff; fill: currentColor; }
:root[data-tint-icons] :is(.bg-key, .bg-key-bg, .ciel-switch-on, .text-white, svg.text-white) path[stroke=currentColor]:not(mask path) { stroke: currentColor; }
"#;

/// Extra styles this window needs: resize edges, and a dark logo on the light theme.
const OWN: &str = r#"
/* Appearance -> Sharpen artwork: the full player's Canvas goes through the filter look.rs adds. */
:root[data-crisp] [data-full-art] video[data-song-clip] { filter: url(#ciel-crisp); }
.edge { position: fixed; z-index: var(--z-modal); }
.edge.north, .edge.south { left: 6px; right: 6px; height: 4px; cursor: ns-resize; }
.edge.east, .edge.west { top: 6px; bottom: 6px; width: 4px; cursor: ew-resize; }
.edge.north { top: 0; } .edge.south { bottom: 0; }
.edge.east { right: 0; } .edge.west { left: 0; }
.edge.north.east, .edge.north.west, .edge.south.east, .edge.south.west { width: 6px; height: 6px; }
.edge.north.east { top: 0; right: 0; left: auto; bottom: auto; cursor: nesw-resize; }
.edge.north.west { top: 0; left: 0; right: auto; bottom: auto; cursor: nwse-resize; }
.edge.south.east { bottom: 0; right: 0; left: auto; top: auto; cursor: nwse-resize; }
.edge.south.west { bottom: 0; left: 0; right: auto; top: auto; cursor: nesw-resize; }
:root[data-theme=light] img.ciel-logo { filter: invert(1); }
/* Christmas: snow over Home. */
.ciel-snow { position: sticky; top: 0; height: 0; pointer-events: none; z-index: 5; }
.ciel-snow > div { position: relative; height: 100vh; overflow: hidden; }
.ciel-snow i { position: absolute; top: -10px; border-radius: 50%; background: rgb(255 255 255 / .55); animation: ciel-snow linear infinite; }
:root[data-theme=light] .ciel-snow i { background: rgb(143 180 220 / .75); }
@keyframes ciel-snow { 0% { transform: translate(0, 0); } 50% { transform: translate(18px, 51vh); } 100% { transform: translate(0, 102vh); } }
@media (prefers-reduced-motion: reduce) { .ciel-snow { display: none; } }
/* The phone's gradient and mesh move inside their own picture. */
:root:is([data-ciel-accent-style=gradient], [data-ciel-accent-style=mesh])[data-ciel-accent] :is(.bg-key-bg, .bg-key, .ciel-switch-on) { background-size: 100% 100%; background-origin: border-box; animation: none; }
/* The full-screen player steps back while a dialog is up over it. */
.ciel-full-player { transition: transform .42s var(--spring-soft), opacity .32s ease-in-out, border-radius .32s ease-in-out; }
body:has([data-modal]) .ciel-full-player:not(:has([data-modal])) { transform: translate3d(0, 0, 0) scale(.92); opacity: .72; border-radius: 22px; transition: transform .48s var(--spring-envelope), opacity .32s ease-in-out, border-radius .32s ease-in-out; }
body:has([data-modal]) .ciel-full-dim:has(+ .ciel-full-player:not(:has([data-modal]))) { opacity: 1; transition-delay: 0s; }
/* A Canvas is a tall film (9:16). Its box takes that shape, with the controls under it,
   or beside it when the window is wide and nothing else is (morph.rs marks the player). */
.ciel-full-player[data-canvas] [data-fs-player] { --canvas: min(calc((100dvh - 340px) * 9 / 16), 84vw); width: max(var(--canvas), 312px); align-items: center; }
.ciel-full-player[data-canvas] :is([data-fs-art-slot], [data-full-art]) { width: var(--canvas); }
.ciel-full-player[data-canvas] [data-full-art] { aspect-ratio: 9 / 16; }
.ciel-full-player[data-canvas] [data-fs-player] > * { transition: translate .5s ease-in-out, opacity .5s ease-in-out; }
.ciel-full-player[data-canvas] [data-fs-player] > :last-child { width: 100%; }
.ciel-full-player[data-canvas] div:not([data-lyrics]):has(> [data-fs-player]) { grid-template-columns: auto; }
@media (min-width: 768px) { .ciel-full-player[data-canvas] div[data-lyrics]:has(> [data-fs-player]) { grid-template-columns: auto minmax(0, 38vw); } }
/* While the pointer rests the controls are put away, as Spotify does over a Canvas. */
.ciel-full-player[data-canvas][data-idle]:not(:has([data-lyrics])) { cursor: none; }
.ciel-full-player[data-canvas][data-idle]:not(:has([data-lyrics])) > button { opacity: 0; pointer-events: none; }
.ciel-full-player[data-canvas][data-idle] div:not([data-lyrics]) > [data-fs-player] > :last-child:not(:hover) { opacity: 0; pointer-events: none; translate: 0 32px; }
@media (min-aspect-ratio: 6/5) {
  .ciel-full-player[data-canvas] div:not([data-lyrics]) > [data-fs-player] { --canvas: min(calc((100dvh - 128px) * 9 / 16), 40vw); --side: clamp(312px, 30vw, 420px); --apart: clamp(24px, 4vw, 64px); flex-direction: row; width: auto; gap: var(--apart); }
  .ciel-full-player[data-canvas] div:not([data-lyrics]) > [data-fs-player] > :last-child { width: var(--side); }
  /* Put away, they slide off to the side and the film takes the middle. */
  .ciel-full-player[data-canvas][data-idle] div:not([data-lyrics]) > [data-fs-player] > :last-child:not(:hover) { translate: 48px 0; }
  .ciel-full-player[data-canvas][data-idle] div:not([data-lyrics]) > [data-fs-player]:not(:has(> :last-child:hover)) > :first-child { translate: calc((var(--side) + var(--apart)) / 2) 0; }
}
/* The change of shape, eased by the browser. */
.ciel-full-player[data-shaping] [data-fs-art-slot] { view-transition-name: ciel-art; }
.ciel-full-player[data-shaping] [data-fs-player] > :last-child { view-transition-name: ciel-controls; }
::view-transition-group(*) { animation-duration: .5s; animation-timing-function: ease-in-out; }
/* Lyrics and Up Next beside the cover ease in and out (morph.rs moves the rest). */
.ciel-full-player [data-fs-side] { animation: column-in .5s ease-in-out backwards; }
.ciel-full-player [data-fs-side][data-leaving] { animation: ciel-side-out .5s ease-in-out forwards; pointer-events: none; }
@keyframes ciel-side-out { to { opacity: 0; translate: 28px; } }
.ciel-full-player aside.animate-slide-in { animation-timing-function: ease-in-out; }
:root[data-reduce-motion] .ciel-full-player [data-leaving] { display: none; }
@media (prefers-reduced-motion: reduce) { .ciel-full-player [data-fs-side] { animation: none; } .ciel-full-player [data-fs-side][data-leaving] { display: none; } }
/* A signature's ink follows the page it is on, its own tint before the theme. */
[data-theme=dark], [data-tint=dark] { --ciel-ink: 1; }
[data-theme=light], [data-tint=light] { --ciel-ink: 0; }
img.ciel-ink { filter: brightness(0) invert(var(--ciel-ink, 1)); }
img.ciel-ink.ciel-scan { filter: brightness(0) invert(var(--ciel-ink, 1)) drop-shadow(0 2px 12px #00000033); }
/* Undoes what the browser gives a popover; a menu's own classes still win. */
@layer base { :where([popover]) { margin: 0; border: 0; inset: auto; width: auto; height: auto; color: inherit; background: transparent; } }
.home-chips { display: flex; gap: 8px; overflow-x: auto; padding: 6px var(--body-gutter) 2px; scrollbar-width: none; }
.home-chips button { flex: none; padding: 5px 14px; border-radius: 1000px; background: var(--systemQuinary); font: var(--callout-emphasized); }
.home-chips button[aria-pressed=true] { background: var(--keyColor); color: #fff; }
.speed-dial { display: grid; grid-auto-flow: column; grid-template-rows: repeat(3, auto); grid-auto-columns: 132px; justify-content: start; gap: 8px; overflow-x: auto; padding: 0 var(--body-gutter); scroll-padding-inline: var(--body-gutter); scrollbar-width: none; }
.speed-tile { position: relative; display: block; width: 100%; overflow: hidden; border-radius: 10px; cursor: pointer; }
.speed-tile > span { position: absolute; inset: auto 0 0; z-index: 1; padding: 10px 7px 5px; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; text-align: left; font: 500 12px/16px var(--font-family); color: #fff; background: linear-gradient(transparent, rgb(0 0 0 / 0.6)); }
.explore-heroes { display: flex; gap: 20px; overflow-x: auto; padding: 0 var(--body-gutter); scrollbar-width: none; }
.explore-heroes li { flex: none; width: min(88%, 360px); }
.explore-heroes button { display: flex; flex-direction: column; width: 100%; min-width: 0; text-align: left; font-size: 20px; line-height: 1.25; cursor: pointer; }
.explore-heroes button > span { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
.explore-heroes button > :last-child { margin-top: 8px; }
.explore-heroes .explore-kind { min-height: 14px; font: 600 11px/14px var(--font-family); color: var(--systemSecondary); }
.ciel-menu-in { animation: ciel-menu-in .27s cubic-bezier(.22, 1, .36, 1); }
@keyframes ciel-menu-in { from { opacity: 0; transform: translateY(5px) scale(.94); } }
/* The now-playing bars, each rising and falling at its own pace. */
.ciel-bars > span { transform: scaleY(.38); animation: ciel-bar-a 1040ms linear infinite paused; }
.ciel-bars > span:nth-child(2) { transform: scaleY(.78); animation-name: ciel-bar-b; animation-duration: 1300ms; }
.ciel-bars > span:nth-child(3) { transform: scaleY(.52); animation-name: ciel-bar-c; animation-duration: 1560ms; }
.ciel-bars[data-playing] > span { animation-play-state: running; }
:root[data-reduce-motion] .ciel-bars > span { animation: none; }
@media (prefers-reduced-motion: reduce) { .ciel-bars > span { animation: none; } }
@keyframes ciel-bar-a { 0%, 50%, 100% { transform: scaleY(.38); } 25%, 75% { transform: scaleY(1); } }
@keyframes ciel-bar-b { 0%, 50%, 100% { transform: scaleY(.78); } 23.85%, 76.15% { transform: scaleY(1); } }
@keyframes ciel-bar-c { 0%, 50%, 100% { transform: scaleY(.52); } 23.08%, 76.92% { transform: scaleY(1); } }
"#;

/// The whole stylesheet of the window.
pub fn sheet() -> String {
    let regular = data(
        "font/woff2",
        include_bytes!("../../assets/sf-pro-display-regular.woff2"),
    );
    let bold = data(
        "font/woff2",
        include_bytes!("../../assets/sf-pro-display-bold.woff2"),
    );
    [
        compiled::MAIN,
        compiled::LIVE_PICKS,
        compiled::FULL_SCREEN,
        compiled::REPLAY_STORY,
        utilities::CSS,
        glass::CSS,
        OWN,
        TINT,
        lyrics::CSS,
    ]
    .concat()
    .replace("/assets/sf-pro-display-regular-DTdwZzjo.woff2", &regular)
    .replace("/assets/sf-pro-display-bold-lFmsu3_A.woff2", &bold)
    .replace("/brand/waves-white-transparent.svg", &LOGO)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_in_the_stylesheet_is_left_to_load() {
        let sheet = sheet();
        for (at, _) in sheet.match_indices("url(") {
            let rest = &sheet[at + 4..];
            let local = rest.trim_start_matches(['"', '\'']);
            assert!(
                local.starts_with("data:") || local.starts_with('#'),
                "{}",
                rest.chars().take(60).collect::<String>()
            );
        }
    }
}
