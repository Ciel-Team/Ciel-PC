//! Keyboard shortcuts.

use std::rc::Rc;

use dioxus::prelude::*;

use crate::{
    nav::{Route, use_nav},
    panel::{Panels, Side},
    state::{Heard, use_runtime},
    ui::menu::use_menu,
};

const VOLUME_STEP: f64 = 0.05;

/// The search box, while on screen, so it can be focused.
#[derive(Clone, Copy)]
pub struct SearchBox(pub Signal<Option<Rc<MountedData>>>);

/// Counts volume key presses, so the volume level briefly appears.
#[derive(Clone, Copy)]
pub struct VolumeReveal(pub Signal<u32>);

/// Tells Rust when the keyboard is in a text field, so typing never runs a shortcut. One
/// place for every field: the shortcuts listen on the whole window.
const TYPING: &str = r"
const tell = () => dioxus.send(!!document.activeElement?.matches(
    'select, textarea, [contenteditable=true], input:not([type=button], [type=checkbox], [type=radio], [type=range])'));
addEventListener('focusin', tell);
addEventListener('focusout', () => setTimeout(tell));
await new Promise(() => {});
";

/// Text fields and sliders keep their own keys; Escape still closes things.
pub fn stay(event: KeyboardEvent) {
    if event.key() != Key::Named(NamedKey::Escape) {
        event.stop_propagation();
    }
}

pub fn use_shortcuts() -> Callback<KeyboardEvent> {
    let runtime = use_runtime();
    let heard = use_context::<Heard>();
    let nav = use_nav();
    let mut menu = use_menu().0;
    let mut panels = use_context::<Panels>();
    let search = use_context::<SearchBox>().0;
    let mut reveal = use_context::<VolumeReveal>().0;
    let mut typing = use_signal(|| false);
    use_future(move || async move {
        let mut focus = document::eval(TYPING);
        while let Ok(now) = focus.recv::<bool>().await {
            typing.set(now);
        }
    });
    use_callback(move |event: KeyboardEvent| {
        let held = event.modifiers();
        let command = held.contains(Modifiers::CONTROL) || held.contains(Modifiers::META);
        let key = event.key();
        if key == Key::Named(NamedKey::Escape) {
            // Close the menu first, then whatever covers the page.
            if menu.peek().is_some() {
                menu.set(None);
            } else if *panels.full.peek() {
                panels.full.set(false);
            } else {
                panels.side.set(None);
            }
            return;
        }
        // A text field keeps every other key, Ctrl+arrows included.
        if *typing.peek() {
            return;
        }
        if held.contains(Modifiers::ALT) {
            match key {
                Key::Named(NamedKey::ArrowLeft) => nav.back(),
                Key::Named(NamedKey::ArrowRight) => nav.forward(),
                _ => {}
            }
            return;
        }
        if menu.peek().is_some() {
            return;
        }
        let typed = match &key {
            Key::Character(typed) => typed.to_lowercase(),
            _ => String::new(),
        };
        let player = runtime.player();
        if (command && typed == "f") || (!command && typed == "/") {
            event.prevent_default();
            match (nav.here(), search.peek().clone()) {
                (Route::Search, Some(field)) => {
                    spawn(async move {
                        let _ = field.set_focus(true).await;
                    });
                }
                _ => nav.go(Route::Search),
            }
            return;
        }
        match key {
            Key::Named(NamedKey::ArrowLeft) if command => runtime.back(),
            Key::Named(NamedKey::ArrowRight) if command => runtime.next(),
            Key::Named(way @ (NamedKey::ArrowUp | NamedKey::ArrowDown)) => {
                let step = match way {
                    NamedKey::ArrowUp => VOLUME_STEP,
                    _ => -VOLUME_STEP,
                };
                let volume = heard.now.peek().volume;
                player.set_volume(((volume + step).clamp(0.0, 1.0) * 100.0).round() / 100.0);
                reveal += 1;
            }
            _ if command => return,
            _ => match typed.as_str() {
                " " => player.play_pause(),
                "m" => {
                    reveal += 1;
                    player.mute();
                }
                "l" => panels.toggle(Side::Lyrics),
                "f" => {
                    let full = *panels.full.peek();
                    if full || heard.now.peek().track.is_some() {
                        panels.full.set(!full);
                    }
                }
                _ => return,
            },
        }
        // Stops a focused button being pressed too, and the page from scrolling.
        event.prevent_default();
    })
}
