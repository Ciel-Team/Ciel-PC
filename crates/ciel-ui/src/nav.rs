//! The open page, with back and forward history.

use ciel_core::youtube::Library;
use dioxus::prelude::*;

use crate::pages::settings::Which;

#[derive(Clone, Debug, PartialEq)]
pub enum Route {
    Search,
    Home,
    Explore,
    Radio,
    Library,
    Studio,
    YearByYear,
    Moods,
    Section(Library),
    Album(String),
    Artist(String),
    Playlist(String),
    Browse {
        id: String,
        params: Option<String>,
        title: String,
    },
    LocalMusic,
    Downloads,
    Settings,
    Setting(Which),
    Replay,
    Party,
    Spotify,
    SpotifyPlaylist(String),
    Import,
    ImportFrom(String),
}

impl Route {
    /// The sidebar rows, in order.
    pub const SIDEBAR: [(Self, &'static str, &'static str); 5] = [
        (Self::Search, "Search", "Magnifyingglass"),
        (Self::Home, "Home", "MusicNoteHouseFill"),
        (Self::Explore, "Explore", "SquareGrid2x2Fill"),
        (Self::Radio, "Radio", "DotRadiowavesLeftAndRight"),
        (Self::Library, "Library", "MusicNoteSquareStackFill"),
    ];

    /// A unique key for each page.
    pub fn key(&self) -> String {
        format!("{self:?}")
    }
}

#[derive(Clone, Copy)]
pub struct Nav {
    stack: Signal<Vec<Route>>,
    at: Signal<usize>,
}

/// Visited pages, capped since nobody goes back that far.
const KEPT: usize = 50;

fn visit(stack: &mut Vec<Route>, at: usize, to: Route) -> usize {
    if stack.get(at) == Some(&to) {
        return at;
    }
    stack.truncate(at + 1);
    stack.push(to);
    if stack.len() > KEPT {
        stack.remove(0);
    }
    stack.len() - 1
}

impl Nav {
    pub fn use_new(first: Route) -> Self {
        Self {
            stack: use_signal(|| vec![first]),
            at: use_signal(|| 0),
        }
    }

    pub fn here(&self) -> Route {
        self.stack.read()[(self.at)()].clone()
    }

    pub fn go(mut self, to: Route) {
        let at = *self.at.peek();
        let now = visit(&mut self.stack.write(), at, to);
        self.at.set(now);
    }

    pub fn back(mut self) {
        let at = *self.at.peek();
        self.at.set(at.saturating_sub(1));
    }

    pub fn forward(mut self) {
        let at = *self.at.peek();
        let last = self.stack.peek().len() - 1;
        self.at.set((at + 1).min(last));
    }

    pub fn can_back(&self) -> bool {
        (self.at)() > 0
    }
}

pub fn use_nav() -> Nav {
    use_context()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn going_somewhere_new_forgets_what_was_ahead() {
        let mut stack = vec![Route::Home, Route::Explore, Route::Radio];
        assert_eq!(visit(&mut stack, 0, Route::Search), 1);
        assert_eq!(stack, [Route::Home, Route::Search]);
        assert_eq!(visit(&mut stack, 1, Route::Search), 1);
        assert_eq!(stack.len(), 2);
    }
}
