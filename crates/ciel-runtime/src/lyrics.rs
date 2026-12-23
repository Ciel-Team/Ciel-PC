//! Which lyric line is sung when, and a clock that moves smoothly enough to watch.

use std::time::Instant;

use ciel_core::lyrics::Line;

/// A shorter break gets no dots.
const LEAST_DOTS: i64 = 7000;
/// The next line comes into view this long before it is sung.
const EARLY: (i64, i64) = (350, 500);
/// Further off than this the song was moved, so the lyrics jump too.
const JUMP: f64 = 300.0;

/// When a line starts, and when it stops being lit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub from: i64,
    pub to: i64,
}

/// The lines worth showing, each with its time: lit until the next one starts, or longer
/// where two overlap.
pub fn arrange(lines: Vec<Line>) -> Vec<(Line, Span)> {
    let starts: Vec<i64> = lines.iter().map(|line| line.from).collect();
    let mut all = Vec::with_capacity(lines.len());
    for (i, line) in lines.into_iter().enumerate() {
        let next = starts.get(i + 1).copied();
        if line.is_gap() && next.is_none_or(|next| next - line.from < LEAST_DOTS) {
            continue;
        }
        let end = line.end().unwrap_or(line.from);
        // The last one stays lit.
        let to = next.map_or(i64::from(i32::MAX), |next| next.max(end));
        let from = line.from;
        all.push((line, Span { from, to }));
    }
    all
}

/// The line to keep in view.
pub fn focus(spans: &[Span], now: i64) -> Option<usize> {
    let early = |i: usize| {
        let gap = i.checked_sub(1).map_or(0, |b| spans[i].from - spans[b].to);
        gap.clamp(EARLY.0, EARLY.1)
    };
    (0..spans.len())
        .rev()
        .find(|i| spans[*i].from - early(*i) <= now)
}

/// The player reports its position in jumps; this moves smoothly between them.
#[derive(Default)]
pub struct Steady(Option<(Instant, f64)>);

impl Steady {
    /// The moment to show, in milliseconds, for a song that is at `heard`.
    pub fn step(&mut self, at: Instant, heard: f64, playing: bool, speed: f64) -> f64 {
        let shown = match self.0 {
            Some((before, shown)) if playing => {
                let passed = at.duration_since(before).as_secs_f64() * 1000.0 * speed;
                let off = heard - (shown + passed);
                if off.abs() > JUMP {
                    heard
                } else {
                    // Run slightly faster or slower so it never steps backwards.
                    shown + passed + off.clamp(-passed * 0.5, passed * 0.25)
                }
            }
            _ => heard,
        };
        self.0 = Some((at, shown));
        shown
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn keeps_long_breaks_only() {
        let lines = [(0, ""), (5000, "a"), (9000, ""), (12000, "b"), (15000, "")];
        let lines = lines.map(|(from, text)| Line::plain(from, text));
        let all = arrange(lines.into());
        let shown: Vec<_> = all.iter().map(|(line, _)| line.text.as_str()).collect();
        assert_eq!(shown, ["a", "b"]);
        let long = arrange(vec![Line::plain(0, ""), Line::plain(8000, "a")]);
        assert_eq!(long[0].1, Span { from: 0, to: 8000 });
    }

    #[test]
    fn looks_ahead_to_the_next_line() {
        let spans = [(1000, 5000), (5000, 9000)].map(|(from, to)| Span { from, to });
        assert_eq!(focus(&spans, 0), None);
        assert_eq!(focus(&spans, 4600), Some(0));
        assert_eq!(focus(&spans, 4700), Some(1));
    }

    #[test]
    fn walks_evenly_and_jumps_when_moved() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut steady = Steady::default();
        assert_eq!(steady.step(at(0), 1000.0, true, 1.0), 1000.0);
        // The player is 100 ms behind: slow down, but keep moving forward.
        assert_eq!(steady.step(at(16), 916.0, true, 1.0), 1008.0);
        assert_eq!(steady.step(at(32), 60_000.0, true, 1.0), 60_000.0);
        assert_eq!(steady.step(at(48), 59_900.0, false, 1.0), 59_900.0);
    }
}
