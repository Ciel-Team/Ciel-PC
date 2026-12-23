//! What the lines are drawn from: the lyrics found and the song position.

use std::time::Instant;

use ciel_core::lyrics::Line;
use ciel_runtime::lyrics::Span;

#[derive(PartialEq)]
pub struct Sheet {
    /// The song these are for.
    pub id: String,
    /// Who had them.
    pub source: ciel_core::lyrics::Source,
    pub lines: Vec<Line>,
    /// When each of `lines` is sung.
    pub spans: Vec<Span>,
    pub timed: bool,
    /// Timed word by word, so it can be sung along to.
    pub words: bool,
}

/// Where the song was when the line in view last changed, or it was paused or moved.
#[derive(Clone, Copy, PartialEq)]
pub struct Moment {
    pub line: Option<usize>,
    /// Milliseconds into the song.
    pub at: i64,
    pub playing: bool,
    since: Instant,
    /// Counts the changes, so the sweep over the words starts again with each.
    pub edition: u32,
}

impl Default for Moment {
    fn default() -> Self {
        Self {
            line: None,
            at: 0,
            playing: false,
            since: Instant::now(),
            edition: 0,
        }
    }
}

impl Moment {
    pub fn next(self, line: Option<usize>, at: i64, playing: bool) -> Self {
        Self {
            line,
            at,
            playing,
            since: Instant::now(),
            edition: self.edition.wrapping_add(1),
        }
    }

    /// Whether the position jumped instead of moving on normally.
    pub fn moved(&self, now: i64) -> bool {
        let passed = if self.playing {
            self.since.elapsed().as_millis() as i64
        } else {
            0
        };
        (now - self.at - passed).abs() > 700
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seek_is_noticed_and_running_on_is_not() {
        let paused = Moment::default().next(Some(0), 5000, false);
        assert!(!paused.moved(5100));
        assert!(paused.moved(9000));
    }
}
