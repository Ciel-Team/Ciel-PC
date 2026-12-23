//! What the Automix overview asks the player: the two songs, and how they are mixed.
//
// From AutoMix (https://github.com/heydavidf/automix), Copyright (C) 2026 David Finnegan.
// AGPL-3.0-only: see crates/ciel-audio/src/automix/LICENSE-AGPL and NOTICE.txt.

use std::{io::Cursor, sync::Arc};

use anyhow::Result;
use ciel_audio::{
    Frame,
    automix::{Picture, Track, picture},
};
use ciel_core::model;

use super::Engine;
use crate::player::analyser::Analyser;

pub struct Side {
    pub track: model::Track,
    /// Nothing until it has been analysed.
    pub song: Option<Arc<Track>>,
    pub seconds: f64,
}

pub struct Overview {
    pub out: Side,
    pub inn: Side,
    pub picture: Picture,
    /// The mix is in the speaker's hands, and how much of it has been heard.
    pub live: bool,
    pub progress: Option<f64>,
    analyser: Analyser,
}

impl Overview {
    /// Fetches and decodes a whole song: away from the window and the player.
    pub fn decoder(&self) -> impl Fn(&str) -> Result<Vec<Frame>> + Send + 'static {
        let analyser = self.analyser.clone();
        move |id| ciel_audio::decode_all(Cursor::new(analyser.sound(id)?))
    }
}

impl Engine {
    /// Nothing when no mix is coming: Automix is off, or nothing comes next.
    pub(in crate::player::engine) fn overview(&self) -> Option<Overview> {
        let automix = &self.automix;
        let running = automix.running.as_ref();
        let song = |id: &str| {
            let mut entries = self.queue.entries().iter();
            let entry = entries.find(|entry| entry.track.video_id == id)?;
            Some(entry.track.clone())
        };
        let (out, inn) = match (running, &automix.pair) {
            (Some(_), Some((out, inn))) => (song(out)?, song(inn)?),
            _ => (
                self.queue.current()?.track.clone(),
                self.queue.upcoming()?.clone(),
            ),
        };
        if !self.settings.automix {
            return None;
        }
        let [out, inn] = [out, inn].map(|track| {
            automix.analyser.request(&track.video_id);
            let song = automix.analyser.get(&track.video_id);
            let known = song.as_ref().map(|song| song.duration_sec);
            Side {
                seconds: known.or(track.duration_sec).unwrap_or_default(),
                track,
                song,
            }
        });
        let looped = running.map_or(automix.prepared.as_ref(), |r| {
            r.looped.as_ref().map(|(prepared, _)| prepared)
        });
        Some(Overview {
            picture: picture(
                out.song.as_deref().map(Track::as_outgoing).as_ref(),
                inn.song.as_deref(),
                out.seconds,
                self.settings.automix_bars,
                running.map(|r| &r.plan),
                looped.map(|prepared| &prepared.plan),
            ),
            live: running.is_some(),
            progress: running.and_then(|r| Some((r.clock.seconds()? / r.plan.duration).min(1.0))),
            analyser: automix.analyser.clone(),
            out,
            inn,
        })
    }
}
