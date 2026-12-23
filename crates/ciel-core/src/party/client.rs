//! Listen Together on the client side: create, join and leave a party over HTTP, then
//! keep a WebSocket on its own thread that tracks the party's state, the server's clock
//! and our place in it. Every change is reported to `changed`.

mod socket;

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use ureq::Agent;

use super::{
    Clock, Member, Membership, PartyQueue, Playback, Preview, SERVER, Snapshot, clean_code,
    clean_server,
};

const KICK_BLOCK: Duration = Duration::from_secs(24 * 60 * 60);
const CHECK_AFTER_FAILURES: u32 = 3;
const UNREACHABLE: &str = "Couldn’t reach the party server.";
const PATIENCE: Duration = Duration::from_secs(15);
/// How many recent party events are kept.
const MOST_ACTIVITY: usize = 100;

/// Something somebody in the party did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Activity {
    pub action: String,
    pub by: String,
    pub at_ms: i64,
    pub detail: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Connection {
    #[default]
    Offline,
    Connecting,
    Live,
}

/// The party as this app last heard it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub code: Option<String>,
    pub server: Option<String>,
    pub you: Option<Member>,
    pub members: Vec<Member>,
    pub max_members: i64,
    pub host_only_control: bool,
    pub playback: Playback,
    pub queue: PartyQueue,
    pub connection: Connection,
    pub clock_synced: bool,
    /// To the server and back.
    pub round_trip_ms: i64,
    /// The newest first; kept from one party to the next.
    pub activity: Vec<Activity>,
    pub error: Option<String>,
}

impl State {
    /// Only the host may change what plays.
    pub fn locked(&self) -> bool {
        self.code.is_some()
            && self.host_only_control
            && !self.you.as_ref().is_some_and(|you| you.is_host)
    }
}

/// Who joins: a hash of the YouTube account, as version 2 makes it, and the name shown.
#[derive(Clone, Debug)]
pub struct Identity {
    pub user_id: String,
    pub device_id: String,
    pub display_name: String,
    pub avatar_url: Option<String>,
}

#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct PartyError {
    pub code: String,
    pub message: String,
}

impl PartyError {
    fn new(code: &str, message: &str) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

struct Session {
    token: String,
    out: Sender<String>,
    stop: Arc<AtomicBool>,
}

struct Inner {
    state: Mutex<State>,
    clock: Mutex<Clock>,
    session: Mutex<Option<Session>>,
    /// shortcut: kept only while Ciel is open, where version 2 keeps it a day across
    /// restarts; save it if people rejoin after a restart.
    kicked: Mutex<HashMap<String, Instant>>,
    changed: Box<dyn Fn() + Send + Sync>,
}

#[derive(Clone)]
pub struct Client(Arc<Inner>);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn agent() -> Agent {
    Agent::config_builder()
        .timeout_global(Some(PATIENCE))
        .http_status_as_error(false)
        .build()
        .into()
}

fn answer<T: serde::de::DeserializeOwned>(
    response: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
) -> Result<T, PartyError> {
    let mut response = response.map_err(|_| PartyError::new("unreachable", UNREACHABLE))?;
    let status = response.status().as_u16();
    let body: Value = response.body_mut().read_json().unwrap_or(Value::Null);
    if !(200..300).contains(&status) {
        let code = body["error"]
            .as_str()
            .map_or(format!("http_{status}"), str::to_owned);
        let message = body["message"].as_str().map_or_else(
            || {
                if status == 422 {
                    "This account can’t be used to jam.".into()
                } else {
                    format!("The party server said {status}.")
                }
            },
            str::to_owned,
        );
        return Err(PartyError { code, message });
    }
    serde_json::from_value(body)
        .map_err(|_| PartyError::new("protocol", "The party server’s answer made no sense."))
}

impl Client {
    pub fn new(changed: impl Fn() + Send + Sync + 'static) -> Self {
        let state = State {
            max_members: 5,
            ..State::default()
        };
        Self(Arc::new(Inner {
            state: Mutex::new(state),
            clock: Mutex::default(),
            session: Mutex::default(),
            kicked: Mutex::default(),
            changed: Box::new(changed),
        }))
    }

    pub fn state(&self) -> State {
        lock(&self.0.state).clone()
    }

    pub fn server_now(&self) -> Option<i64> {
        lock(&self.0.clock).server_now()
    }

    /// Where the party's song is now, in ms.
    pub fn position(&self) -> Option<i64> {
        let now = self.server_now();
        lock(&self.0.state).playback.position_at(now)
    }

    /// How long until a song set to start at a moment still to come starts.
    pub fn wait_to_start(&self) -> i64 {
        let state = lock(&self.0.state);
        match (state.playback.is_playing, self.server_now()) {
            (true, Some(now)) => (state.playback.anchor_ms - now).max(0),
            _ => 0,
        }
    }

    fn fail(&self, problem: PartyError) -> PartyError {
        lock(&self.0.state).error = Some(problem.message.clone());
        (self.0.changed)();
        problem
    }

    fn refuse_if_kicked(&self, code: &str) -> Result<(), PartyError> {
        let kicked = lock(&self.0.kicked)
            .get(code)
            .is_some_and(|at| at.elapsed() < KICK_BLOCK);
        if kicked {
            Err(PartyError::new(
                "kicked",
                "You were removed from this party. You can rejoin tomorrow.",
            ))
        } else {
            Ok(())
        }
    }

    pub fn create(&self, me: &Identity, autoplay: bool) -> Result<String, PartyError> {
        self.create_at(SERVER, me, autoplay)
    }

    /// Starts a party on a server of the person's own.
    pub fn create_at(
        &self,
        server: &str,
        me: &Identity,
        autoplay: bool,
    ) -> Result<String, PartyError> {
        let base = clean_server(server).unwrap_or_else(|| SERVER.into());
        self.leave();
        let body = json!({
            "userId": me.user_id, "deviceId": me.device_id, "displayName": me.display_name,
            "avatarUrl": me.avatar_url, "maxMembers": 5, "autoplayEnabled": autoplay,
        });
        let membership = answer(agent().post(format!("{base}/api/parties")).send_json(body))
            .map_err(|p| self.fail(p))?;
        Ok(self.adopt(&base, membership))
    }

    pub fn join(
        &self,
        raw: &str,
        server: Option<&str>,
        me: &Identity,
    ) -> Result<String, PartyError> {
        let code = clean_code(raw)
            .ok_or_else(|| PartyError::new("bad_code", "A party code is 6 letters or digits."))?;
        self.refuse_if_kicked(&code)?;
        let base = server
            .and_then(clean_server)
            .unwrap_or_else(|| SERVER.into());
        let state = self.state();
        if state.code.as_deref() == Some(code.as_str())
            && state.server.as_deref() == Some(base.as_str())
        {
            return Ok(code);
        }
        let body = json!({
            "userId": me.user_id, "deviceId": me.device_id, "displayName": me.display_name, "avatarUrl": me.avatar_url,
        });
        let url = format!("{base}/api/parties/{code}/join");
        let membership = answer(agent().post(url).send_json(body)).map_err(|p| self.fail(p))?;
        self.leave();
        Ok(self.adopt(&base, membership))
    }

    pub fn preview(&self, raw: &str, server: Option<&str>) -> Result<Preview, PartyError> {
        let code = clean_code(raw)
            .ok_or_else(|| PartyError::new("bad_code", "A party code is 6 letters or digits."))?;
        self.refuse_if_kicked(&code)?;
        let base = server
            .and_then(clean_server)
            .unwrap_or_else(|| SERVER.into());
        match answer(
            agent()
                .get(format!("{base}/api/parties/{code}/preview"))
                .call(),
        ) {
            Err(problem) if problem.code == "http_404" => Ok(Preview {
                code,
                max_members: 5,
                ..Preview::default()
            }),
            found => found,
        }
    }

    fn adopt(&self, server: &str, membership: Membership) -> String {
        *lock(&self.0.clock) = Clock::default();
        let party: Snapshot = membership.party;
        let activity = std::mem::take(&mut lock(&self.0.state).activity);
        *lock(&self.0.state) = State {
            code: Some(membership.code.clone()),
            server: Some(server.to_owned()),
            you: Some(membership.you),
            members: party.members,
            max_members: party.max_members,
            host_only_control: party.host_only_control,
            playback: party.playback,
            queue: party.queue,
            connection: Connection::Connecting,
            activity,
            ..State::default()
        };
        let (out, outgoing) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let url = format!(
            "{}/ws/parties/{}",
            server.replacen("http", "ws", 1),
            membership.code
        );
        *lock(&self.0.session) = Some(Session {
            token: membership.token.clone(),
            out,
            stop: stop.clone(),
        });
        let (client, token) = (self.clone(), membership.token);
        thread::spawn(move || client.keep_connected(&url, &token, &outgoing, &stop));
        (self.0.changed)();
        membership.code
    }

    /// Leaves the party, if in one, and lets go of its place on the server.
    pub fn leave(&self) {
        let session = lock(&self.0.session).take();
        let before = {
            let mut state = lock(&self.0.state);
            let next = State {
                max_members: 5,
                activity: std::mem::take(&mut state.activity),
                ..State::default()
            };
            std::mem::replace(&mut *state, next)
        };
        *lock(&self.0.clock) = Clock::default();
        let Some(session) = session else { return };
        session.stop.store(true, Relaxed);
        if let (Some(code), Some(server)) = (before.code, before.server) {
            let bearer = format!("Bearer {}", session.token);
            thread::spawn(move || {
                let _ = agent()
                    .post(format!("{server}/api/parties/{code}/leave"))
                    .header("Authorization", bearer)
                    .send_empty();
            });
        }
        (self.0.changed)();
    }

    fn send(&self, frame: &Value) {
        if let Some(session) = &*lock(&self.0.session) {
            let _ = session.out.send(frame.to_string());
        }
    }

    /// One of the party's controls: `play`, `pause`, `seek`, `setTrack`, `setQueue`, `queueAdd`…
    pub fn control(&self, action: &str, body: Value) {
        let mut frame = json!({ "type": "control", "action": action });
        if let (Some(frame), Value::Object(body)) = (frame.as_object_mut(), body) {
            frame.extend(body);
        }
        self.send(&frame);
    }

    fn set(&self, change: impl FnOnce(&mut State)) {
        change(&mut lock(&self.0.state));
        (self.0.changed)();
    }
}
