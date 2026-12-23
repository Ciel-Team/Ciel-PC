//! Replay: each song heard is saved on the player's thread, in version 2's file.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

mod clips;

use chrono::Local;
use ciel_core::{
    model::Track,
    replay::{self, Period, Recorder, Session, Summary},
};

use crate::player::Now;
pub use clips::{Clips, Heard};

/// What was heard, shared by the player's thread and whoever shows it.
#[derive(Clone)]
pub struct Replay(Arc<Mutex<Kept>>);

struct Kept {
    file: PathBuf,
    recorder: Recorder,
    sessions: Vec<Session>,
}

impl Kept {
    fn keep(&mut self, session: Session) {
        if let Err(problem) = replay::add(&self.file, &session) {
            eprintln!("replay: {problem:#}");
        }
        self.sessions.push(session);
    }
}

impl Replay {
    pub fn open(profile: &Path) -> Self {
        let file = profile.join("replay.jsonl");
        let sessions = replay::load(&file);
        Self(Arc::new(Mutex::new(Kept {
            file,
            recorder: Recorder::default(),
            sessions,
        })))
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Told every change of the player. Gives back the play that just ended, if it counted.
    pub fn look(&self, now: &Now) -> Option<Session> {
        let at = ciel_core::unix_ms() as i64;
        let mut kept = self.kept();
        let over = kept
            .recorder
            .hear(now.track.as_ref(), now.playing, f64::from(now.position), at);
        let session = over?;
        kept.keep(session.clone());
        session.counted.then_some(session)
    }

    /// This month's songs heard, newest first, which Radio starts stations from.
    pub fn this_month(&self) -> Vec<Track> {
        let start = Period::Month.start(Local::now());
        let kept = self.kept();
        let mut heard: Vec<&Session> = kept
            .sessions
            .iter()
            .filter(|s| s.started_at >= start && s.listened_ms > 0)
            .collect();
        heard.sort_by_key(|s| std::cmp::Reverse(s.started_at));
        heard.into_iter().map(Session::track).collect()
    }

    /// Keeps what was heard of the song playing when Ciel closes.
    pub fn finish(&self) -> Option<Session> {
        let mut kept = self.kept();
        let session = kept.recorder.finish()?;
        kept.keep(session.clone());
        session.counted.then_some(session)
    }

    /// When the first song counted was heard, in ms since 1970.
    pub fn since(&self) -> Option<i64> {
        let kept = self.kept();
        let heard = kept.sessions.iter().filter(|s| s.listened_ms > 0);
        heard.map(|s| s.started_at).min()
    }

    /// Every play so far, oldest first.
    pub fn sessions(&self) -> Vec<Session> {
        self.kept().sessions.clone()
    }

    pub fn summary(&self, period: Period) -> Summary {
        replay::summarize(&self.kept().sessions, period, Local::now())
    }

    /// Adds sessions from a backup or another player, passing over those already here.
    /// Returns how many were new.
    pub fn take_in(&self, sessions: Vec<Session>) -> usize {
        let mut kept = self.kept();
        let known: HashSet<String> = kept.sessions.iter().map(|s| s.id.clone()).collect();
        let new: Vec<Session> = sessions
            .into_iter()
            .filter(|s| !known.contains(&s.id))
            .collect();
        if let Err(problem) = replay::add_all(&kept.file, &new) {
            eprintln!("replay: {problem:#}");
        }
        let count = new.len();
        kept.sessions.extend(new);
        kept.sessions.sort_by_key(|s| s.started_at);
        count
    }

    /// Forgets everything heard.
    pub fn clear(&self) -> anyhow::Result<()> {
        let mut kept = self.kept();
        replay::clear(&kept.file)?;
        kept.sessions.clear();
        kept.recorder = Recorder::default();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_taken_in_is_kept_once() {
        let folder = std::env::temp_dir().join(format!("ciel-replay-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let heard = Session {
            id: "one".into(),
            listened_ms: 60_000,
            started_at: 1,
            ..Session::default()
        };
        let replay = Replay::open(&folder);
        assert_eq!(replay.take_in(vec![heard.clone()]), 1);
        assert_eq!(replay.take_in(vec![heard]), 0);
        assert_eq!(Replay::open(&folder).summary(Period::All).total_ms, 60_000);
        replay.clear().unwrap();
        assert_eq!(Replay::open(&folder).summary(Period::All).total_ms, 0);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
