//! Getting a loop mix ready away from the player: both songs' lyrics and sound, and the bars.
//
// From AutoMix (https://github.com/heydavidf/automix), Copyright (C) 2026 David Finnegan.
// AGPL-3.0-only: see crates/ciel-audio/src/automix/LICENSE-AGPL and NOTICE.txt.

use std::{
    io::Cursor,
    sync::{Arc, mpsc::channel},
    thread,
    time::{Duration, Instant},
};

use ciel_audio::{
    RATE,
    automix::{
        IN_REGION_SEC, Line, LoopPlan, LoopTimes, OUT_REGION_SEC, Plan, Region, Style, SungSpans,
        Track, plan_loop_mix, sung_spans,
    },
};
use ciel_core::{lyrics::Found, model};

use super::Engine;
use crate::player::Order;

/// The outgoing loop starts at least this far ahead of the playhead when it's chosen.
const LOOP_SETUP_SEC: f64 = 15.0;
/// How long to wait for lyrics; after that, only the vocal mask says which bars are
/// instrumental.
const LYRICS_WAIT: Duration = Duration::from_secs(8);

pub struct Prepared {
    pub pair: (String, String),
    pub plan: LoopPlan,
    pub out: Arc<Region>,
    pub inn: Arc<Region>,
}

impl Prepared {
    pub fn as_plan(&self, times: &LoopTimes) -> Plan {
        Plan {
            style: Style::Loop,
            mix_out: self.plan.out.loop_.0,
            mix_in: self.plan.in_.loop_.0,
            duration: times.element,
            rate: self.plan.fold,
            swap_db: 0.0,
            bar: self.plan.out.beat_sec * 4.0,
            reason: None,
        }
    }
}

impl Engine {
    pub(super) fn prepare_loop(
        &self,
        pair: (String, String),
        out: Track,
        next: Track,
        position: f64,
    ) {
        let analyser = self.automix.analyser.clone();
        let current = self.queue.current().map(|entry| entry.track.clone());
        let songs = [current, self.queue.upcoming().cloned()];
        let lyrics = songs.map(|song| {
            let (send, receive) = channel();
            let online = self.online.clone();
            thread::spawn(move || {
                let found = song.and_then(|song: model::Track| online.lyrics(&song));
                send.send(found.as_ref().and_then(sung))
            });
            receive
        });
        thread::spawn(move || {
            let patience = Instant::now() + LYRICS_WAIT;
            let region = |id: &str, from: f64, to: f64| -> Option<Arc<Region>> {
                let frames = ciel_audio::decode_all(Cursor::new(analyser.sound(id).ok()?)).ok()?;
                let to = to.min(frames.len() as f64 / f64::from(RATE));
                Some(Arc::new(Region::of(&frames, from.max(0.0), to)))
            };
            // One song decoded at a time, and only the stretch its deck plays kept.
            let prepared = region(
                &out.key,
                out.duration_sec - OUT_REGION_SEC,
                out.duration_sec,
            )
            .and_then(|out_region| {
                let in_region = region(&next.key, 0.0, IN_REGION_SEC)?;
                let [sung_out, sung_in] = lyrics.map(|lyrics| {
                    let left = patience.saturating_duration_since(Instant::now());
                    lyrics.recv_timeout(left).ok().flatten()
                });
                let plan = plan_loop_mix(
                    &out,
                    &out_region,
                    &next,
                    &in_region,
                    position + LOOP_SETUP_SEC,
                    sung_out.as_ref(),
                    sung_in.as_ref(),
                )?;
                Some(Box::new(Prepared {
                    pair: pair.clone(),
                    plan,
                    out: out_region,
                    inn: in_region,
                }))
            });
            analyser.send(Order::LoopPrepared(pair, prepared));
        });
    }

    pub(in crate::player::engine) fn loop_prepared(
        &mut self,
        pair: (String, String),
        prepared: Option<Box<Prepared>>,
    ) {
        if self.automix.pair.as_ref() == Some(&pair) && self.automix.waiting.is_none() {
            self.automix.prepared = prepared.filter(|p| p.pair == pair);
        }
    }
}

/// Where the song is sung; nothing when its lyrics aren't timed.
fn sung(found: &Found) -> Option<SungSpans> {
    let lines: Vec<Line> = found
        .lines
        .iter()
        .map(|line| Line {
            time_ms: line.from.max(0) as u64,
            end_ms: line.end().map(|end| end.max(0) as u64),
            blank: line.is_gap(),
        })
        .collect();
    found.timed().then(|| sung_spans(&lines))
}
