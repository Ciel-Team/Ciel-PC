//! A loop mix on the clock: its tempo beat by beat, and where each song is in itself.
//
// Ciel's, on AutoMix's grids. AGPL-3.0-only with the rest of this folder (NOTICE.md).

use super::{LoopPlan, SETTLE_BARS};

/// A plan on the clock, in seconds from when the outgoing song reaches its loop.
#[derive(Clone, Debug, PartialEq)]
pub struct LoopTimes {
    /// Beat k of the mix, in outgoing beats.
    pub beats: Vec<f64>,
    /// Middle of the ramp: the app moves to the incoming song.
    pub handoff: f64,
    pub release: f64,
    /// The incoming song plays on its own from here, at `element_track_time`.
    pub element: f64,
    pub element_track_time: f64,
}

impl LoopPlan {
    fn beat_count(&self) -> usize {
        (self.total_bars * 4.0).round() as usize
    }

    fn ramp(&self) -> (usize, usize) {
        let from = (self.enter_bars * 4) as usize;
        (from, from + (self.ramp_bars * 4) as usize)
    }

    /// The master tempo over outgoing beat `k`.
    pub fn tempo(&self, k: usize) -> f64 {
        let (from, to) = self.ramp();
        let target = self.in_.bpm / self.fold;
        match k {
            k if k < from => self.out.bpm,
            k if k >= to => target,
            k => {
                self.out.bpm
                    + (target - self.out.bpm) * ((k - from) as f64 + 0.5) / (to - from) as f64
            }
        }
    }

    pub fn times(&self) -> LoopTimes {
        let beats = self.beat_count();
        let settle = (SETTLE_BARS * 4.0 / self.fold).round() as usize;
        let mut times = vec![0.0];
        for k in 0..beats + settle {
            times.push(times[k] + 60.0 / self.tempo(k));
        }
        let (release, element) = (times[beats], times[beats + settle]);
        let (from, to) = self.ramp();
        LoopTimes {
            handoff: times[(from + to).div_ceil(2)],
            release,
            element,
            element_track_time: self.in_.loop_.1 + (element - release),
            beats: times,
        }
    }

    /// Where a side is in its song at `t` seconds into the mix: looping and following the
    /// tempo; nothing where that side isn't playing from its loop.
    pub fn position(&self, times: &LoopTimes, outgoing: bool, t: f64) -> Option<f64> {
        if t < 0.0 {
            return None;
        }
        if t >= times.release {
            return (!outgoing).then_some(self.in_.loop_.1 + (t - times.release));
        }
        let bt = &times.beats;
        let k = bt.partition_point(|b| *b <= t).saturating_sub(1);
        let fraction = ((t - bt[k]) / (bt[k + 1] - bt[k])).min(1.0);
        if outgoing {
            let beats = (self.out.bars * 4) as usize;
            Some(self.out.loop_.0 + ((k % beats) as f64 + fraction) * self.out.beat_sec)
        } else {
            let beats = f64::from(self.in_.bars * 4);
            Some(
                self.in_.loop_.0
                    + ((k as f64 * self.fold) % beats + fraction * self.fold) * self.in_.beat_sec,
            )
        }
    }

    /// Where the outgoing (and incoming) loop starts beat `k`, and its speed over it.
    pub fn beat_input(&self, outgoing: bool, k: usize) -> (f64, f64) {
        let tempo = self.tempo(k);
        if outgoing {
            let beats = (self.out.bars * 4) as usize;
            (
                self.out.loop_.0 + (k % beats) as f64 * self.out.beat_sec,
                tempo * self.out.beat_sec / 60.0,
            )
        } else {
            let beats = f64::from(self.in_.bars * 4);
            let per_beat = self.fold * self.in_.beat_sec;
            (
                self.in_.loop_.0 + (k as f64 * self.fold) % beats * self.in_.beat_sec,
                tempo * per_beat / 60.0,
            )
        }
    }
}
