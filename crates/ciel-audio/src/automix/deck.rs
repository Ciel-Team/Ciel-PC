//! A DJ deck: plays a song, or a loop of it, at any speed without changing its pitch.
//
// AutoMix's deck idea (https://github.com/heydavidf/automix), Copyright (C) 2026 David
// Finnegan. AGPL-3.0-only: see LICENSE-AGPL and NOTICE.txt in this folder.

use std::{
    sync::{Arc, atomic::Ordering::Relaxed},
    time::Duration,
};

use super::Region;
use crate::{Frame, RATE, mix::Voice, stretch::Stretch};

/// Frames processed at a time, so a speed change takes effect within 1.3 ms.
const BLOCK: usize = 64;

enum Feed {
    Song(Voice),
    Region {
        region: Arc<Region>,
        cursor: f64,
        looping: Option<(f64, f64)>,
    },
}

pub struct Deck {
    feed: Feed,
    stretch: Stretch,
    rate: f64,
    /// Changes of speed to come: (frames played, speed).
    glide: Vec<(u64, f64)>,
    played: u64,
    owed: f64,
    input: Vec<Frame>,
    out: [Frame; BLOCK],
    at: usize,
}

impl Deck {
    /// How many seconds a deck's count of played frames is ahead of what is heard,
    /// because of the stretcher's delay.
    pub fn lag(rate: f64) -> f64 {
        let (input, output) = Stretch::default().latency();
        (input as f64 + output as f64 * rate) / f64::from(RATE)
    }

    /// Seconds of input before the start the deck must be given, to start cleanly there.
    pub fn lead() -> f64 {
        Stretch::default().latency().0 as f64 / f64::from(RATE)
    }

    /// Gives `voice` sound from `lead()` seconds before the start, less `missing` frames
    /// if the song did not reach back that far. Waits until the sound is decoded.
    pub fn song(voice: Voice, rate: f64, missing: usize) -> Self {
        let mut deck = Self::new(Feed::Song(voice), rate);
        let lead = deck.stretch.latency().0;
        let mut before = vec![[0.0; 2]; missing.min(2 * lead)];
        let wanted = 2 * lead - before.len();
        before.extend((0..wanted).map(|_| deck.pull_waiting()));
        deck.prime(&before);
        deck
    }

    /// Plays `region` from `at` seconds into its song.
    pub fn region(region: Arc<Region>, at: f64, rate: f64) -> Self {
        let rate_hz = f64::from(RATE);
        let cursor = (at - region.start_sec) * rate_hz;
        let mut deck = Self::new(
            Feed::Region {
                region: region.clone(),
                cursor,
                looping: None,
            },
            rate,
        );
        let lead = deck.stretch.latency().0 as f64;
        let from = (cursor - lead).round() as i64;
        let before: Vec<Frame> = (from..from + 2 * lead as i64)
            .map(|i| {
                usize::try_from(i)
                    .ok()
                    .and_then(|i| region.frames.get(i))
                    .copied()
                    .unwrap_or_default()
            })
            .collect();
        if let Feed::Region { cursor, .. } = &mut deck.feed {
            *cursor += lead;
        }
        deck.prime(&before);
        deck
    }

    fn new(feed: Feed, rate: f64) -> Self {
        Self {
            feed,
            stretch: Stretch::default(),
            rate,
            glide: Vec::new(),
            played: 0,
            owed: 0.0,
            input: Vec::new(),
            out: [[0.0; 2]; BLOCK],
            at: BLOCK,
        }
    }

    /// The stretcher has a delay, so that much is played and thrown away first. What is
    /// heard next is the real start.
    fn prime(&mut self, before: &[Frame]) {
        self.stretch.seek(before, self.rate);
        let latency = self.stretch.latency().1;
        let mut dropped = vec![[0.0; 2]; latency];
        let input = self.read((latency as f64 * self.rate).round() as usize);
        self.stretch.process(&input, &mut dropped);
    }

    fn pull_waiting(&mut self) -> Frame {
        match &mut self.feed {
            Feed::Song(voice) => voice
                .frames
                .recv_timeout(Duration::from_secs(5))
                .inspect(|_| {
                    voice.heard.frames.fetch_add(1, Relaxed);
                })
                .unwrap_or_default(),
            Feed::Region { .. } => self.read(1)[0],
        }
    }

    fn read(&mut self, count: usize) -> Vec<Frame> {
        match &mut self.feed {
            Feed::Song(voice) => (0..count).map(|_| voice.next()).collect(),
            Feed::Region {
                region,
                cursor,
                looping,
            } => (0..count)
                .map(|_| {
                    if let Some((start, end)) = looping
                        && *cursor >= *end
                    {
                        *cursor -= *end - *start;
                    }
                    let frame = region
                        .frames
                        .get(*cursor as usize)
                        .copied()
                        .unwrap_or_default();
                    *cursor += 1.0;
                    frame
                })
                .collect(),
        }
    }

    pub fn set_rate(&mut self, rate: f64) {
        self.rate = rate;
    }

    /// Steps the speed back to 1 after a blend: (frames from now, speed).
    pub fn glide(&mut self, steps: impl IntoIterator<Item = (u64, f64)>) {
        let now = self.played;
        self.glide = steps
            .into_iter()
            .map(|(after, rate)| (now + after, rate))
            .collect();
    }

    /// Loops [start, end) of the song, in its seconds, as the deck reaches it.
    pub fn looping(&mut self, span: Option<(f64, f64)>) {
        if let Feed::Region {
            region, looping, ..
        } = &mut self.feed
        {
            let frames = |t: f64| (t - region.start_sec) * f64::from(RATE);
            *looping = span.map(|(a, b)| (frames(a), frames(b)));
        }
    }

    /// Stops looping. If it has just wrapped round, it carries on past the loop's end
    /// instead of from its start.
    pub fn unloop(&mut self) {
        if let Feed::Region {
            cursor, looping, ..
        } = &mut self.feed
            && let Some((start, end)) = looping.take()
            && *cursor - start < (end - start) / 2.0
        {
            *cursor += end - start;
        }
    }

    pub fn heard(&self) -> u64 {
        match &self.feed {
            Feed::Song(voice) => voice.heard.frames.load(Relaxed),
            Feed::Region { .. } => self.played,
        }
    }

    /// Whether the song on the deck has nothing more to give.
    pub(crate) fn ran_out(&self) -> bool {
        matches!(&self.feed, Feed::Song(voice) if voice.heard.ended.load(Relaxed))
    }

    pub fn into_voice(self) -> Option<Voice> {
        match self.feed {
            Feed::Song(voice) => Some(voice),
            Feed::Region { .. } => None,
        }
    }

    pub fn next_frame(&mut self) -> Frame {
        if self.at == BLOCK {
            while let Some(&(at, rate)) = self.glide.first()
                && at <= self.played
            {
                self.rate = rate;
                self.glide.remove(0);
            }
            let wanted = BLOCK as f64 * self.rate + self.owed;
            let count = wanted.floor() as usize;
            self.owed = wanted - count as f64;
            self.input = self.read(count);
            self.stretch.process(&self.input, &mut self.out);
            self.at = 0;
        }
        self.played += 1;
        self.at += 1;
        self.out[self.at - 1]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A click every half second from 0.25 s, for finding where a deck is.
    fn clicks(seconds: f64) -> Region {
        let rate = RATE as usize;
        let frames = (0..(seconds * rate as f64) as usize)
            .map(|i| {
                if (i + rate / 4) % (rate / 2) < 24 {
                    [0.9; 2]
                } else {
                    [0.0; 2]
                }
            })
            .collect();
        Region {
            start_sec: 0.0,
            duration: seconds,
            frames,
        }
    }

    fn loudest(frames: &[Frame]) -> f64 {
        let at = frames
            .iter()
            .enumerate()
            .max_by(|a, b| a.1[0].abs().total_cmp(&b.1[0].abs()))
            .unwrap()
            .0;
        at as f64 / f64::from(RATE)
    }

    #[test]
    fn starts_where_asked_at_any_speed_and_loops() {
        let region = Arc::new(clicks(20.0));
        for rate in [1.0, 0.9, 1.2] {
            // From 4.6 s the next click is at 4.75 s: 0.15 s of song, so 0.15 / rate to
            // hear.
            let mut deck = Deck::region(region.clone(), 4.6, rate);
            let out: Vec<Frame> = (0..RATE / 4).map(|_| deck.next_frame()).collect();
            let error = loudest(&out) - 0.15 / rate;
            assert!(error.abs() < 0.003, "{rate}: {error}");
        }
        let mut deck = Deck::region(region, 1.0, 1.0);
        deck.looping(Some((1.0, 1.5)));
        let out: Vec<Frame> = (0..RATE * 2).map(|_| deck.next_frame()).collect();
        // the click at 1.25 s comes round every half second
        let second = loudest(&out[RATE as usize..]) + 1.0;
        assert!(((second - 0.25) % 0.5).abs() < 0.003, "{second}");
    }
}
