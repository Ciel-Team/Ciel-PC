//! The small window the tray's card lives in: when it shows, and where.

use std::{
    path::Path,
    time::{Duration, Instant},
};

use dioxus::{
    desktop::{
        DesktopContext, LogicalSize, Window, WindowBuilder, WindowConfig,
        tao::dpi::{PhysicalPosition, PhysicalSize},
        window,
    },
    prelude::*,
};

use super::{card::Card, style::CSS};
use crate::{i18n, player::small_window, state::use_runtime};

const WIDTH: f64 = 268.0;
/// Until the card has been measured.
const TALL: f64 = 290.0;
/// A press this soon after the card hid is the press that hid it.
const SAME_PRESS: Duration = Duration::from_millis(300);
/// Focus Windows moves about while the card appears.
const SETTLING: Duration = Duration::from_millis(140);
const HEARS: &str = "window.addEventListener('blur', () => dioxus.send('blur'));\
    window.addEventListener('keydown', (e) => { if (e.key === 'Escape') dioxus.send('escape'); });\
    await new Promise(() => {});";

/// A rectangle of the screen, in its own pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Space {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// What the tray icon last asked of its card.
#[derive(Clone, Copy, PartialEq)]
pub struct Press {
    pub turn: u32,
    /// Where the icon is, to show or put away the card by it; `None` only puts it away.
    pub icon: Option<Space>,
}

#[derive(Clone, Copy)]
pub struct TrayAsked(pub Signal<Option<Press>>);

/// Ciel's own window: inside the card, `window()` is the card's.
#[derive(Clone)]
pub(super) struct Main(pub DesktopContext);

/// The card, made when it is first asked for and then kept.
#[component]
pub fn TrayPopup() -> Element {
    let TrayAsked(asked) = use_context();
    match asked.read().is_some() {
        true => rsx! { Held {} },
        false => rsx! {},
    }
}

#[component]
fn Held() -> Element {
    use_context_provider(|| Main(window()));
    let config = config(use_runtime().online().profile());
    rsx! {
        Window { config, onclose: move |()| {}, Sheet {} }
    }
}

fn config(profile: &Path) -> WindowConfig {
    let frame = WindowBuilder::new()
        .with_title("Ciel Tray")
        .with_inner_size(LogicalSize::new(WIDTH, TALL))
        .with_visible(false)
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top(true)
        .with_resizable(false)
        .with_maximizable(false);
    #[cfg(windows)]
    let frame = {
        use dioxus::desktop::tao::platform::windows::WindowBuilderExtWindows;
        frame.with_skip_taskbar(true).with_undecorated_shadow(false)
    };
    let page = format!(
        "<!DOCTYPE html><html {}><head><meta charset=\"utf-8\"><title>Ciel Tray</title>\
         <style>{CSS}</style></head><body><div id=\"root\"></div></body></html>",
        i18n::page_language()
    );
    small_window(frame, page, profile)
}

#[component]
fn Sheet() -> Element {
    let TrayAsked(asked) = use_context();
    let Main(main) = use_context();
    let popup = use_hook(window);
    let mut tall = use_signal(|| TALL);
    let mut anchor = use_signal(|| None::<Space>);
    let mut shown_at = use_signal(Instant::now);
    let mut hidden_at = use_signal(|| None::<Instant>);
    let mut listing = use_signal(|| false);
    // Whether Ciel's window was there when the card opened.
    let mut open = use_signal(|| true);

    let hide = use_callback({
        let popup = popup.clone();
        move |()| {
            if popup.window.is_visible() {
                popup.window.set_visible(false);
                hidden_at.set(Some(Instant::now()));
            }
        }
    });
    use_effect({
        let popup = popup.clone();
        move || {
            let Some(press) = asked() else { return };
            let Some(icon) = press.icon.filter(|_| !popup.window.is_visible()) else {
                return hide.call(());
            };
            if hidden_at.peek().is_some_and(|at| at.elapsed() < SAME_PRESS) {
                return;
            }
            listing.set(false);
            open.set(main.window.is_visible() && !main.window.is_minimized());
            anchor.set(Some(icon));
            shown_at.set(Instant::now());
            settle(&popup, icon, *tall.peek());
            popup.window.set_visible(true);
            popup.window.set_focus();
            if let Err(problem) = popup.webview.focus() {
                eprintln!("tray card: {problem}");
            }
        }
    });
    // The card grows and shrinks with what it shows.
    use_effect(move || {
        let tall = tall();
        if let Some(icon) = *anchor.peek() {
            settle(&popup, icon, tall);
        }
    });
    // Asked for once the card is on its page: a script sent before the page has loaded is lost.
    let listen = move |_| {
        spawn(async move {
            let mut heard = document::eval(HEARS);
            while let Ok(what) = heard.recv::<String>().await {
                match what.as_str() {
                    "escape" if *listing.peek() => listing.set(false),
                    "escape" => hide.call(()),
                    _ if shown_at.peek().elapsed() > SETTLING => hide.call(()),
                    _ => {}
                }
            }
        });
    };

    rsx! {
        div { class: "card", role: "dialog", "aria-label": "Ciel",
            onmounted: listen,
            onresize: move |event| {
                if let Ok(size) = event.get_border_box_size()
                    && size.height > 0.0
                {
                    tall.set(size.height.ceil());
                }
            },
            Card { listing, open: open(), onhide: hide }
        }
    }
}

/// Sizes the card's window and puts it by the tray icon.
fn settle(popup: &DesktopContext, icon: Space, tall: f64) {
    let (free, scale) = screen_of(popup, icon);
    let size = (WIDTH * scale, tall.clamp(160.0, 440.0) * scale);
    let (x, y) = place(icon, free, size, scale);
    popup.window.set_outer_position(PhysicalPosition::new(x, y));
    popup
        .window
        .set_inner_size(PhysicalSize::new(size.0, size.1));
}

/// The part of the icon's screen that windows may use, and that screen's scale.
#[cfg(windows)]
fn screen_of(_: &DesktopContext, icon: Space) -> (Space, f64) {
    let screen = ciel_platform::shell::screen::screen(Some((icon.x as i32, icon.y as i32)));
    let free = Space {
        x: screen.free.x.into(),
        y: screen.free.y.into(),
        width: screen.free.width.into(),
        height: screen.free.height.into(),
    };
    (free, screen.scale.into())
}

/// The part of the icon's screen that windows may use, and that screen's scale.
#[cfg(not(windows))]
fn screen_of(popup: &DesktopContext, icon: Space) -> (Space, f64) {
    // tao knows no work area. The tray is in the menu bar there, so the screen serves.
    let holds = |monitor: &dioxus::desktop::tao::monitor::MonitorHandle| {
        let (at, size) = (monitor.position(), monitor.size());
        let across = icon.x - f64::from(at.x);
        let down = icon.y - f64::from(at.y);
        (0.0..f64::from(size.width)).contains(&across)
            && (0.0..f64::from(size.height)).contains(&down)
    };
    let monitor = popup.window.available_monitors().find(holds);
    let Some(monitor) = monitor.or_else(|| popup.window.primary_monitor()) else {
        return (icon, 1.0);
    };
    let (at, size) = (monitor.position(), monitor.size());
    let screen = Space {
        x: at.x.into(),
        y: at.y.into(),
        width: size.width.into(),
        height: size.height.into(),
    };
    (screen, monitor.scale_factor())
}

/// Above a tray at the bottom of the screen, below one at the top, and never off it.
fn place(icon: Space, free: Space, size: (f64, f64), scale: f64) -> (f64, f64) {
    let [side, edge, gap] = [6.0, 4.0, 8.0].map(|length| length * scale);
    // The near edge wins where the screen is too small for both.
    let within = |at: f64, from: f64, to: f64| at.min(to).max(from).round();
    let right = free.x + free.width - size.0 - side;
    let x = within(icon.x + (icon.width - size.0) / 2.0, free.x + side, right);
    let bottom = free.y + free.height;
    let y = match icon.y + icon.height / 2.0 < free.y + free.height / 2.0 {
        true => (icon.y + icon.height).max(free.y) + gap,
        false => icon.y.min(bottom) - size.1 - gap,
    };
    (x, within(y, free.y + edge, bottom - size.1 - edge))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_towards_the_screen_and_stays_on_it() {
        let space = |x, y, width, height| Space {
            x,
            y,
            width,
            height,
        };
        let screen = space(0.0, 0.0, 1920.0, 1040.0);
        // A tray at the right end of a bottom taskbar.
        let below = space(1890.0, 1048.0, 24.0, 24.0);
        assert_eq!(place(below, screen, (268.0, 300.0), 1.0), (1646.0, 732.0));
        // A menu bar along the top.
        let above = space(600.0, 0.0, 24.0, 24.0);
        assert_eq!(place(above, screen, (268.0, 300.0), 1.0), (478.0, 32.0));
    }
}
