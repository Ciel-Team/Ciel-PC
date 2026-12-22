//! Plays on their way to the services. They wait on disk, so one made offline, or just
//! before Ciel closed, is sent later.

use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::Failure;
use crate::{
    replay::Session,
    store::{JsonFile, Layout},
};

/// The oldest make room past this many, some weeks of listening.
const MOST: usize = 2000;
const WAITING: &str = "waiting";

#[derive(Serialize, Deserialize)]
struct Waiting {
    service: String,
    play: Session,
}

pub struct Queue(JsonFile);

impl Queue {
    pub fn open(profile: &Path) -> Result<Self> {
        let file = profile.join("ciel-scrobbles.json");
        Ok(Self(JsonFile::open(file, Layout::Compact)?))
    }

    fn waiting(&self) -> Vec<Waiting> {
        let kept = self.0.get(WAITING).cloned().unwrap_or_default();
        serde_json::from_value(kept).unwrap_or_default()
    }

    fn keep(&mut self, mut waiting: Vec<Waiting>) -> Result<()> {
        waiting.drain(..waiting.len().saturating_sub(MOST));
        self.0.set(WAITING, json!(waiting));
        self.0.save()
    }

    /// Adds one play for each of these services.
    pub fn add(&mut self, services: &[&str], play: &Session) -> Result<()> {
        if services.is_empty() {
            return Ok(());
        }
        let mut waiting = self.waiting();
        waiting.extend(services.iter().map(|service| Waiting {
            service: (*service).to_owned(),
            play: play.clone(),
        }));
        self.keep(waiting)
    }

    /// Sends the oldest first, and says how many still wait. After a failure that may pass,
    /// the rest of that service's plays wait too. One that can never work is dropped, as
    /// is one for a service that `send` no longer knows.
    pub fn send(
        &mut self,
        mut send: impl FnMut(&str, &Session) -> Option<Result<(), Failure>>,
    ) -> Result<usize> {
        let mut waiting = self.waiting();
        if waiting.is_empty() {
            return Ok(0);
        }
        let mut stuck: Vec<String> = Vec::new();
        waiting.retain(|next| {
            if stuck.contains(&next.service) {
                return true;
            }
            match send(&next.service, &next.play) {
                Some(Err(failure)) => {
                    eprintln!("{}: {failure}", next.service);
                    if failure.retry {
                        stuck.push(next.service.clone());
                    }
                    failure.retry
                }
                Some(Ok(())) | None => false,
            }
        });
        let left = waiting.len();
        self.keep(waiting)?;
        Ok(left)
    }
}
