//! Last.fm's own API, signed with an API key and secret. A build carries them when
//! `LASTFM_API_KEY` and `LASTFM_SECRET` are set, and a listener can type their own.

use anyhow::{Context, Result, ensure};
use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Failure, agent};
use crate::replay::Session;

pub const LASTFM_SERVER: &str = "https://ws.audioscrobbler.com/2.0/";
/// Where the listener is sent to approve Ciel, and nowhere else.
const APPROVE: &str = "https://www.last.fm/api/auth/";
/// "This token has not been authorized."
const NOT_APPROVED: i64 = 14;

/// The key and secret this build of Ciel was given, if any.
pub fn lastfm_keys() -> Option<(&'static str, &'static str)> {
    let key = option_env!("LASTFM_API_KEY").filter(|k| !k.is_empty())?;
    let secret = option_env!("LASTFM_SECRET").filter(|s| !s.is_empty())?;
    Some((key, secret))
}

/// A connected account. It holds secrets: seal it before saving.
#[derive(Clone, Serialize, Deserialize)]
pub struct LastFm {
    pub server: String,
    pub key: String,
    pub secret: String,
    pub user: String,
    pub session: String,
}

/// A sign-in waiting to be approved in the browser.
pub struct Pending {
    server: String,
    key: String,
    secret: String,
    token: String,
    /// The page to open.
    pub address: String,
}

/// Last.fm's signature: the parameters in name order, then the secret.
fn signature(params: &[(&str, &str)], secret: &str) -> String {
    let mut params = params.to_vec();
    params.sort_unstable();
    let mut hash = Md5::new();
    for (name, value) in params {
        hash.update(name);
        hash.update(value);
    }
    hash.update(secret);
    hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn call(server: &str, secret: &str, params: Vec<(&str, &str)>) -> Result<Value, Failure> {
    let signed = signature(&params, secret);
    let mut form = params;
    form.push(("api_sig", &signed));
    // Not part of the signature.
    form.push(("format", "json"));
    let mut answer = agent().post(server).send_form(form)?;
    let status = answer.status().as_u16();
    let body: Value = answer.body_mut().read_json().unwrap_or_default();
    let code = body["error"].as_i64();
    if code.is_none() && (200..300).contains(&status) {
        return Ok(body);
    }
    let said = body["message"].as_str().map(str::to_owned);
    Err(Failure {
        // 6 and 7: the song itself is wrong, and always will be.
        retry: !matches!(code, Some(6 | 7)),
        message: match code {
            Some(NOT_APPROVED) => "Approve Ciel on the Last.fm page first".into(),
            _ => said.unwrap_or_else(|| format!("Last.fm answered {status}")),
        },
    })
}

/// Asks for a sign-in; the listener then approves it at `Pending::address`.
pub fn lastfm_begin(server: &str, key: &str, secret: &str) -> Result<Pending> {
    let (key, secret) = (key.trim(), secret.trim());
    let plain = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphanumeric());
    ensure!(
        plain(key) && plain(secret),
        "A Last.fm API key and shared secret are needed"
    );
    let params = vec![("method", "auth.getToken"), ("api_key", key)];
    let body = call(server, secret, params)?;
    let token = body["token"].as_str().context("Last.fm sent no token")?;
    ensure!(plain(token), "Last.fm sent a bad token");
    Ok(Pending {
        server: server.to_owned(),
        key: key.to_owned(),
        secret: secret.to_owned(),
        token: token.to_owned(),
        address: format!("{APPROVE}?api_key={key}&token={token}"),
    })
}

/// Once the listener has approved it. Fails with a message to show until they have.
pub fn lastfm_finish(pending: &Pending) -> Result<LastFm> {
    let params = vec![
        ("method", "auth.getSession"),
        ("api_key", &pending.key),
        ("token", &pending.token),
    ];
    let body = call(&pending.server, &pending.secret, params)?;
    let text = |name: &str| body["session"][name].as_str().map(str::to_owned);
    Ok(LastFm {
        server: pending.server.clone(),
        key: pending.key.clone(),
        secret: pending.secret.clone(),
        user: text("name").context("Last.fm sent no user")?,
        session: text("key").context("Last.fm sent no session")?,
    })
}

impl LastFm {
    fn call<'a>(
        &'a self,
        method: &'a str,
        mut params: Vec<(&'a str, &'a str)>,
    ) -> Result<(), Failure> {
        params.extend([
            ("method", method),
            ("api_key", &*self.key),
            ("sk", &*self.session),
        ]);
        call(&self.server, &self.secret, params).map(drop)
    }

    pub(super) fn send(&self, play: &Session, now: bool) -> Result<(), Failure> {
        let at = (play.started_at / 1000).to_string();
        let seconds = (play.duration_sec as u64).to_string();
        let mut params = vec![("artist", &*play.artist), ("track", &*play.title)];
        params.extend(play.album.as_deref().map(|album| ("album", album)));
        if play.duration_sec >= 1.0 {
            params.push(("duration", &seconds));
        }
        if now {
            self.call("track.updateNowPlaying", params)
        } else {
            params.push(("timestamp", &at));
            self.call("track.scrobble", params)
        }
    }

    /// Marks a song as loved on Last.fm, or takes the mark off.
    pub fn love(&self, artist: &str, title: &str, loved: bool) -> Result<(), Failure> {
        let method = if loved { "track.love" } else { "track.unlove" };
        self.call(method, vec![("artist", artist), ("track", title)])
    }
}
