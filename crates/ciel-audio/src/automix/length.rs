//! How long an automatic blend is, chosen from the two songs much as the phone does.

use super::{
    Track, camelot_score,
    grid::BEATS_PER_BAR,
    plan::{folded, stretch_allowed},
};

/// A requested length of this many bars means: choose from the two songs.
pub const AUTO_BARS: f64 = 0.0;
/// The longest an automatic blend runs, in seconds.
const LONGEST: f64 = 12.0;

/// `requested`, unless it leaves the choice open: then four bars, or two where the keys
/// clash, both songs sing or the tempos are too far apart to match.
pub(super) fn chosen_bars(requested: f64, from: &Track, to: Option<&Track>) -> f64 {
    if requested != AUTO_BARS {
        return requested;
    }
    let Some(bpm) = from.bpm.filter(|bpm| *bpm > 0.0) else {
        return 4.0;
    };
    let fight = to.is_some_and(|to| {
        let apart = to
            .bpm
            .is_some_and(|other| !stretch_allowed(folded(bpm / other)));
        apart || keys_clash(from, to) || (sings(from) && sings(to))
    });
    let bar = BEATS_PER_BAR * 60.0 / bpm;
    let least = if bpm >= 140.0 { 6.0 } else { 4.0 };
    let wanted: f64 = if fight { 2.0 } else { 4.0 };
    let bars = ((wanted * bar).clamp(least, LONGEST) / bar).round();
    bars.min((LONGEST / bar).floor()).max(1.0)
}

fn keys_clash(from: &Track, to: &Track) -> bool {
    let sure = |track: &Track| track.camelot.filter(|_| track.key_confidence >= 0.25);
    sure(from)
        .zip(sure(to))
        .is_some_and(|(a, b)| camelot_score(a, b) < 2.5)
}

/// Singing through most of what was listened to.
fn sings(track: &Track) -> bool {
    let heard = || track.vocals.iter().flat_map(|window| window.curve.iter());
    let count = heard().count();
    count > 0 && heard().sum::<f32>() / count as f32 >= 0.62
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_is_short_and_shorter_when_the_songs_fight() {
        let at = |bpm: f64| Track {
            bpm: Some(bpm),
            ..Track::stub("song", 240.0)
        };
        assert_eq!(chosen_bars(AUTO_BARS, &at(124.0), Some(&at(120.0))), 4.0);
        assert_eq!(chosen_bars(AUTO_BARS, &at(124.0), Some(&at(90.0))), 2.0);
        // Twelve seconds at most, however slow the song.
        assert_eq!(chosen_bars(AUTO_BARS, &at(62.0), None), 3.0);
        // A picked length is left alone.
        assert_eq!(chosen_bars(16.0, &at(124.0), None), 16.0);
    }
}
