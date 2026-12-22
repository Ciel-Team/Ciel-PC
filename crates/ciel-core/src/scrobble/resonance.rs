//! Resonance, a self-hosted scrobble server. The requests match Ciel for Android's.

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::Url;

use super::{Failure, accepted, agent};
use crate::replay::Session;

/// A connected account. It holds a secret: seal it before saving.
#[derive(Clone, Serialize, Deserialize)]
pub struct Resonance {
    pub server: String,
    pub user: String,
    pub key: String,
}

/// The address as typed, made into the one requests go to.
pub fn resonance_server(typed: &str) -> Result<String> {
    let typed = typed.trim().trim_end_matches('/');
    let full = if typed.contains("://") {
        typed.to_owned()
    } else {
        format!("https://{typed}")
    };
    let bad = "Type a server address, such as music.example.com";
    ensure!(!typed.is_empty() && full.len() <= 500, bad);
    ensure!(!full.chars().any(char::is_whitespace), bad);
    let url = Url::parse(&full).context(bad)?;
    let plain = matches!(url.scheme(), "http" | "https")
        && url.host_str().is_some()
        && url.path() == "/"
        && url.query().is_none()
        && url.username().is_empty();
    ensure!(plain, bad);
    Ok(full)
}

fn address(server: &str, user: &str, end: &str) -> Result<Url, Failure> {
    let failed = || Failure {
        retry: false,
        message: "That server address is not valid".into(),
    };
    let mut url = Url::parse(server).map_err(|_| failed())?;
    url.path_segments_mut()
        .map_err(|()| failed())?
        .pop_if_empty()
        .extend(["api", "v1", "users", user, end]);
    Ok(url)
}

impl Resonance {
    /// Checks the server knows the user and the key.
    pub fn connect(server: &str, user: &str, key: &str) -> Result<Self> {
        let (server, user, key) = (resonance_server(server)?, user.trim(), key.trim());
        ensure!(
            !user.is_empty() && !key.is_empty(),
            "A user name and an API key are needed"
        );
        let url = address(&server, user, "profile")?;
        let answer = agent()
            .get(url.as_str())
            .header("Authorization", format!("Bearer {key}"))
            .call()?;
        accepted(answer)?;
        Ok(Self {
            server,
            user: user.to_owned(),
            key: key.to_owned(),
        })
    }

    pub(super) fn send(&self, play: &Session, now: bool) -> Result<(), Failure> {
        let end = if now { "nowplaying" } else { "listens" };
        let url = address(&self.server, &self.user, end)?;
        let answer = agent()
            .post(url.as_str())
            .header("Authorization", format!("Bearer {}", self.key))
            .send_json(body(play, now))?;
        accepted(answer)
    }
}

fn body(play: &Session, now: bool) -> Value {
    let mut body = json!({ "artist": play.artist, "track": play.title });
    if let Some(album) = &play.album {
        body["album"] = json!(album);
    }
    let seconds = play.duration_sec as u64;
    if now {
        // How long it stays shown as playing.
        let shown = if seconds == 0 {
            60
        } else {
            seconds.min(86_400)
        };
        body["expires_in"] = json!(shown);
    } else {
        if seconds > 0 {
            body["duration_ms"] = json!(seconds * 1000);
        }
        let at = chrono::DateTime::from_timestamp(play.started_at / 1000, 0).unwrap_or_default();
        body["listened_at"] = json!(at.format("%Y-%m-%dT%H:%M:%SZ").to_string());
    }
    body
}
