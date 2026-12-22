//! Telling ListenBrainz, Last.fm and Resonance what was listened to. ListenBrainz is sent
//! each play as the phone's `ListenBrainzManager` sends it, with the listener's own token.

mod lastfm;
mod queue;
mod resonance;
#[cfg(test)]
mod tests;

use std::time::Duration;

use anyhow::{Result, ensure};
use serde_json::{Value, json};
use ureq::{Agent, Body, http::Response};

pub use lastfm::{LASTFM_SERVER, LastFm, Pending, lastfm_begin, lastfm_finish, lastfm_keys};
pub use queue::Queue;
pub use resonance::{Resonance, resonance_server};

use crate::replay::Session;

const SUBMIT: &str = "https://api.listenbrainz.org/1/submit-listens";
const VALIDATE: &str = "https://api.listenbrainz.org/1/validate-token";

/// A connected service, with what it takes to send to it. It holds secrets.
#[derive(Clone)]
pub enum Service {
    ListenBrainz(String),
    LastFm(LastFm),
    Resonance(Resonance),
}

impl Service {
    pub fn name(&self) -> &'static str {
        match self {
            Self::ListenBrainz(_) => "ListenBrainz",
            Self::LastFm(_) => "Last.fm",
            Self::Resonance(_) => "Resonance",
        }
    }

    /// Records a finished play, or with `now` says what is playing.
    pub fn send(&self, play: &Session, now: bool) -> Result<(), Failure> {
        match self {
            Self::ListenBrainz(token) => {
                let body = if now { playing_now(play) } else { listen(play) };
                let authorization = format!("Token {token}");
                let request = agent().post(SUBMIT);
                accepted(
                    request
                        .header("Authorization", &authorization)
                        .send_json(body)?,
                )
            }
            Self::LastFm(account) => account.send(play, now),
            Self::Resonance(account) => account.send(play, now),
        }
    }
}

/// Why something wasn't accepted.
#[derive(Debug, PartialEq, thiserror::Error)]
#[error("{message}")]
pub struct Failure {
    /// Worth sending again later: the network, a busy server, or an account to reconnect.
    pub retry: bool,
    pub message: String,
}

impl From<ureq::Error> for Failure {
    fn from(error: ureq::Error) -> Self {
        Self {
            retry: true,
            message: error.to_string(),
        }
    }
}

/// An answer with an error status is handed back, so what it says can be read.
fn agent() -> Agent {
    Agent::config_builder()
        .user_agent("Ciel")
        .timeout_global(Some(Duration::from_secs(10)))
        .http_status_as_error(false)
        .build()
        .into()
}

/// Whether a request was accepted, or why it wasn't.
fn accepted(mut answer: Response<Body>) -> Result<(), Failure> {
    let status = answer.status().as_u16();
    if (200..300).contains(&status) {
        return Ok(());
    }
    let body: Value = answer.body_mut().read_json().unwrap_or_default();
    let said = body["error"].as_str().or_else(|| body["message"].as_str());
    Err(Failure {
        // A request the server can't make sense of never will be.
        retry: !matches!(status, 400 | 404 | 422),
        message: said.map_or_else(|| format!("The server answered {status}"), str::to_owned),
    })
}

/// One finished listen, in ListenBrainz's words for it.
pub fn listen(session: &Session) -> Value {
    let mut info = json!({
        "media_player": "Ciel",
        "submission_client": "Ciel",
        "music_service": "music.youtube.com",
        "duration_ms": (session.duration_sec * 1000.0) as u64,
    });
    if session.video_id.len() == 11 {
        info["origin_url"] = json!(format!(
            "https://music.youtube.com/watch?v={}",
            session.video_id
        ));
    }
    let mut metadata = json!({
        "artist_name": session.artist,
        "track_name": session.title,
        "additional_info": info,
    });
    if let Some(album) = &session.album {
        metadata["release_name"] = json!(album);
    }
    json!({
        "listen_type": "single",
        "payload": [{ "listened_at": session.started_at / 1000, "track_metadata": metadata }],
    })
}

/// The same, for a song still playing: ListenBrainz wants no time with it.
fn playing_now(session: &Session) -> Value {
    let mut body = listen(session);
    body["listen_type"] = json!("playing_now");
    if let Some(first) = body["payload"][0].as_object_mut() {
        first.remove("listened_at");
    }
    body
}

/// The ListenBrainz user a token belongs to, or why it doesn't work.
pub fn user_of(token: &str) -> Result<String> {
    let mut answer = agent()
        .get(VALIDATE)
        .header("Authorization", &format!("Token {token}"))
        .call()?;
    let said: Value = answer.body_mut().read_json()?;
    ensure!(
        said["valid"] == true,
        "ListenBrainz didn’t accept this token"
    );
    Ok(said["user_name"].as_str().unwrap_or_default().to_owned())
}
