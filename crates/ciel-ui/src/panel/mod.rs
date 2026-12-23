//! The Up Next and Lyrics side panel.

mod lyrics;
mod queue;

use crate::i18n::tr;
use dioxus::prelude::*;

pub use lyrics::Lyrics;
pub use queue::UpNext;

/// Lyric providers and timing offset, shared by the panel, song menu and Settings.
#[derive(Clone, Copy)]
pub struct LyricsChoices(pub dioxus::prelude::Signal<ciel_core::lyrics::Settings>);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Side {
    UpNext,
    Lyrics,
}

/// Which panel is open, and whether the full-screen player is.
#[derive(Clone, Copy)]
pub struct Panels {
    pub side: Signal<Option<Side>>,
    pub full: Signal<bool>,
}

impl Panels {
    /// The panel's button: opens it, or closes it if it is already there.
    pub fn toggle(mut self, side: Side) {
        let open = *self.side.peek() == Some(side);
        self.side.set((!open).then_some(side));
    }
}

#[component]
pub fn SidePanel() -> Element {
    let panels = use_context::<Panels>();
    // The full-screen player has its own.
    let (Some(side), false) = ((panels.side)(), (panels.full)()) else {
        return rsx! {};
    };
    let label = match side {
        Side::UpNext => tr("Up Next"),
        Side::Lyrics => tr("Lyrics"),
    };
    rsx! {
        aside {
            class: "absolute inset-y-0 right-0 z-(--z-web-chrome) flex w-(--side-panel-width) animate-slide-in flex-col glass-material shadow-glass will-change-transform [contain:layout_style] max-sm:w-full",
            "aria-label": label,
            match side {
                Side::UpNext => rsx! { UpNext { side: true } },
                Side::Lyrics => rsx! { Lyrics {} },
            }
        }
    }
}
