//! Sends requests to YouTube Music, as a signed-out visitor or as the chosen channel.

use std::{
    sync::{Arc, Mutex, PoisonError},
    thread,
    time::Duration,
};

use anyhow::{Context, Result};
use serde_json::{Value, json};
use ureq::{Agent, http::Response};

use super::{
    session::{Cookies, Login, signature},
    streams::Refusals,
};

pub const MUSIC: &str = "https://music.youtube.com";
pub const CLIENT: &str = "WEB_REMIX";
pub const VERSION: &str = "1.20251006.03.00";
/// What the player that hands out songs calls itself; every request says the same.
pub const USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";
const PATIENCE: Duration = Duration::from_secs(30);

/// Cheap to copy: copies share the connection and the account.
#[derive(Clone)]
pub struct YouTube {
    pub(super) agent: Agent,
    /// Shared by every copy, so a new visitor reaches them all.
    visitor: Arc<Mutex<String>>,
    pub(super) country: String,
    pub(super) refusals: Arc<Refusals>,
    session: Option<Arc<Session>>,
}

struct Session {
    cookies: Mutex<Cookies>,
    login: Login,
}

impl YouTube {
    /// Starts as a new signed-out visitor, as a fresh browser would.
    pub fn connect() -> Result<Self> {
        let agent: Agent = Agent::config_builder()
            .user_agent(USER_AGENT)
            .timeout_global(Some(PATIENCE))
            .build()
            .into();
        let (visitor, country) = new_visitor(&agent)?;
        Ok(Self {
            agent,
            visitor: Arc::new(Mutex::new(visitor)),
            country,
            refusals: Arc::default(),
            session: None,
        })
    }

    pub fn signed_in(&self, cookies: Cookies, login: Login) -> Self {
        let cookies = Mutex::new(cookies);
        Self {
            session: Some(Arc::new(Session { cookies, login })),
            ..self.clone()
        }
    }

    pub fn signed_out(&self) -> Self {
        Self {
            session: None,
            ..self.clone()
        }
    }

    pub fn is_signed_in(&self) -> bool {
        self.session.is_some()
    }

    /// The session as YouTube last renewed it, to save.
    pub fn cookies(&self) -> Option<Cookies> {
        let session = self.session.as_ref()?;
        let cookies = session.cookies.lock();
        Some(cookies.unwrap_or_else(PoisonError::into_inner).clone())
    }

    pub(super) fn visitor(&self) -> String {
        self.visitor
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Start as a new visitor, for every copy. YouTube sometimes allows a visitor only
    /// the start of each song, and only a new visitor fixes that.
    pub(super) fn renew_visitor(&self) -> Result<()> {
        let (visitor, _) = new_visitor(&self.agent)?;
        *self.visitor.lock().unwrap_or_else(PoisonError::into_inner) = visitor;
        Ok(())
    }

    /// Where YouTube thinks the person is.
    pub fn country(&self) -> &str {
        &self.country
    }

    /// The same visitor, shown what another country sees.
    pub fn in_country(&self, country: &str) -> Self {
        Self {
            country: country.to_owned(),
            ..self.clone()
        }
    }

    /// Asks YouTube Music; `body` is everything but who is asking.
    pub fn call(&self, endpoint: &str, mut body: Value) -> Result<Value> {
        body["context"] = json!({ "client": {
            "clientName": CLIENT,
            "clientVersion": VERSION,
            "hl": "en",
            "gl": self.country,
            "visitorData": self.visitor(),
        }});
        let url = format!("{MUSIC}/youtubei/v1/{endpoint}?prettyPrint=false");
        let mut answer = persist(|| {
            let request = self.agent.post(&url).header("Origin", MUSIC);
            let mut request = request
                .header("X-Youtube-Client-Name", "67")
                .header("X-Youtube-Client-Version", VERSION);
            for (name, value) in self.signing() {
                request = request.header(name, value);
            }
            request.send_json(&body)
        })
        .with_context(|| format!("YouTube Music didn’t answer ({endpoint})"))?;
        self.renew(&answer);
        Ok(answer.body_mut().read_json()?)
    }

    /// Fetches an address as the account, such as one that reports a play.
    pub(super) fn get(&self, url: &str) -> Result<String> {
        let mut request = self
            .agent
            .get(url)
            .header("X-Goog-Visitor-Id", self.visitor());
        for (name, value) in self.signing() {
            request = request.header(name, value);
        }
        let mut answer = request.call()?;
        self.renew(&answer);
        Ok(answer.body_mut().read_to_string()?)
    }

    fn signing(&self) -> Vec<(&'static str, String)> {
        let Some(session) = &self.session else {
            return Vec::new();
        };
        let cookies = session
            .cookies
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let Some(secret) = cookies.signing_secret() else {
            return Vec::new();
        };
        let mut headers = vec![
            (
                "Authorization",
                signature(crate::unix_ms() / 1000, secret, MUSIC),
            ),
            ("Cookie", cookies.header()),
            ("X-Origin", MUSIC.to_owned()),
            ("X-Goog-AuthUser", session.login.auth_user.clone()),
        ];
        let page = session.login.page_id.clone();
        headers.extend(page.map(|id| ("X-Goog-PageId", id)));
        headers
    }

    /// Google replaces some cookies as it goes, and expects the new ones back.
    fn renew<T>(&self, answer: &Response<T>) {
        if let Some(session) = &self.session {
            let mut cookies = session
                .cookies
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            for header in answer.headers().get_all("set-cookie") {
                header.to_str().into_iter().for_each(|h| cookies.renew(h));
            }
        }
    }
}

/// A new visitor id, and the country YouTube places it in.
fn new_visitor(agent: &Agent) -> Result<(String, String)> {
    let text = persist(|| {
        let mut answer = agent.get("https://www.youtube.com/sw.js_data").call()?;
        answer.body_mut().read_to_string()
    })
    .context("YouTube can’t be reached")?;
    let data: Value = serde_json::from_str(text.trim_start_matches(")]}'"))?;
    let about = &data[0][2][0][0];
    let visitor = about[13].as_str().context("YouTube sent no visitor id")?;
    Ok((
        visitor.to_owned(),
        about[2].as_str().unwrap_or("US").to_owned(),
    ))
}

/// Three tries, waiting a little longer each time. An outright refusal is not asked again.
pub(super) fn persist<T>(
    mut attempt: impl FnMut() -> Result<T, ureq::Error>,
) -> Result<T, ureq::Error> {
    for wait in [250, 500] {
        match attempt() {
            Err(ureq::Error::StatusCode(code)) if code < 500 && code != 429 => {
                return Err(ureq::Error::StatusCode(code));
            }
            Err(_) => thread::sleep(Duration::from_millis(wait)),
            done => return done,
        }
    }
    attempt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tries_three_times_but_takes_no_for_an_answer() {
        let count = |code| {
            let mut tries = 0;
            let _ = persist(|| -> Result<(), _> {
                tries += 1;
                Err(ureq::Error::StatusCode(code))
            });
            tries
        };
        assert_eq!((count(503), count(403)), (3, 1));
    }
}
