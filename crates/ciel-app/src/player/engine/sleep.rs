//! The sleep timer, the phone's SleepTimer.kt by way of Ciel Desktop's `sleepTimer.ts`:
//! pause after so many minutes, or at the end of the playing song, fading the last 30
//! seconds out if asked. The fade rides on the speaker's volume, so the volume setting
//! stays where the listener left it.

use std::{
    f64::consts::FRAC_PI_2,
    time::{Duration, Instant},
};

use super::Engine;

/// SleepTimer.FADE_OUT_DURATION_MS.
const FADE: f64 = 30.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sleep {
    /// Pauses at this moment.
    At(Instant),
    /// Pauses once the playing song ends.
    AfterSong,
}

/// What the timer asks for: how many minutes, the end of this song, or none.
#[derive(Clone, Copy, Debug)]
pub enum SleepFor {
    Minutes(u32),
    AfterSong,
    Off,
}

/// An equal-power curve, so the fade sounds even rather than dropping away at the end.
fn gain(left: f64) -> f64 {
    if left >= FADE {
        1.0
    } else {
        (left.max(0.0) / FADE * FRAC_PI_2).sin()
    }
}

impl Engine {
    pub(super) fn set_sleep(&mut self, wanted: SleepFor) {
        self.sleep = match wanted {
            SleepFor::Minutes(minutes) => Some(Sleep::At(
                Instant::now() + Duration::from_secs(u64::from(minutes) * 60),
            )),
            SleepFor::AfterSong => Some(Sleep::AfterSong),
            SleepFor::Off => None,
        };
        self.sleep_gain(1.0);
    }

    /// Seconds left, while a timer of minutes runs.
    pub(super) fn sleep_left(&self) -> Option<u32> {
        match self.sleep? {
            Sleep::At(at) => Some(
                at.saturating_duration_since(Instant::now())
                    .as_secs_f64()
                    .ceil() as u32,
            ),
            Sleep::AfterSong => None,
        }
    }

    /// The song ended by itself: true when the timer was waiting for that, and is done.
    pub(super) fn sleep_after_song(&mut self) -> bool {
        let done = self
            .sleep
            .take_if(|sleep| *sleep == Sleep::AfterSong)
            .is_some();
        if done {
            self.sleep_gain(1.0);
        }
        done
    }

    /// Each look: the fade, and the pause when the time comes.
    pub(super) fn sleep_ahead(&mut self) {
        let left = match self.sleep {
            None => return,
            Some(Sleep::At(at)) => at.saturating_duration_since(Instant::now()).as_secs_f64(),
            Some(Sleep::AfterSong) => self.duration() - self.position(),
        };
        if matches!(self.sleep, Some(Sleep::At(_))) && left <= 0.0 {
            self.sleep = None;
            if self.playing {
                self.play_pause();
            }
            self.sleep_gain(1.0);
            return;
        }
        let fades = self.settings.sleep_fade_out && self.playing && self.duration() > 0.0;
        self.sleep_gain(if fades { gain(left) } else { 1.0 });
    }

    /// The speaker's volume times `gain`, without touching the saved volume.
    fn sleep_gain(&self, gain: f64) {
        if let Some(speaker) = &self.speaker {
            speaker.set_volume(if self.settings.muted {
                0.0
            } else {
                self.settings.volume * gain
            });
        }
    }
}

/// "1 h 30 min", "45 min", "2 hours".
pub fn sleep_length(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min"),
        (1, 0) => "1 hour".into(),
        (h, 0) => format!("{h} hours"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// "12:04", "1:05:09": the time left on the menu's row.
pub fn countdown(seconds: u32) -> String {
    let (h, m, s) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::{countdown, gain, sleep_length};

    #[test]
    fn the_fade_holds_then_sinks_evenly_to_silence() {
        assert_eq!(gain(31.0), 1.0);
        assert!((gain(15.0) - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-9);
        assert_eq!(gain(0.0), 0.0);
        assert_eq!(gain(-3.0), 0.0);
    }

    #[test]
    fn lengths_and_time_left_read_as_on_the_phone() {
        assert_eq!(sleep_length(45), "45 min");
        assert_eq!(sleep_length(60), "1 hour");
        assert_eq!(sleep_length(90), "1 h 30 min");
        assert_eq!(sleep_length(120), "2 hours");
        assert_eq!(countdown(724), "12:04");
        assert_eq!(countdown(3909), "1:05:09");
    }
}
