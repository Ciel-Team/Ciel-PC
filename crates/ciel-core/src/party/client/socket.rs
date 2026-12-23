//! The party connection, on its own thread: pings to sync the clock, reports of the song
//! position, and each server message applied to the party state.

use std::{
    net::TcpStream,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{Receiver, TryRecvError},
    },
    thread,
    time::{Duration, Instant},
};

use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tungstenite::{Message, client::IntoClientRequest, http::HeaderValue, stream::MaybeTlsStream};

use super::{
    super::{Clock, Member, PartyQueue, Playback, Snapshot, local_ms},
    Activity, CHECK_AFTER_FAILURES, Client, Connection, MOST_ACTIVITY, agent, lock,
};

const PING_EVERY: Duration = Duration::from_secs(15);
const REPORT_EVERY: Duration = Duration::from_secs(10);

fn read<T: DeserializeOwned>(value: &Value) -> Option<T> {
    serde_json::from_value(value.clone()).ok()
}

impl Client {
    pub(super) fn keep_connected(
        &self,
        url: &str,
        token: &str,
        outgoing: &Receiver<String>,
        stop: &AtomicBool,
    ) {
        let (mut backoff, mut failures) = (1000u64, 0);
        while !stop.load(Relaxed) {
            self.set(|state| state.connection = Connection::Connecting);
            match open(url, token) {
                Ok(socket) => {
                    (backoff, failures) = (1000, 0);
                    self.set(|state| (state.connection, state.error) = (Connection::Live, None));
                    self.talk(socket, outgoing, stop);
                }
                Err(problem) => {
                    eprintln!("party socket: {problem:#}");
                    failures += 1;
                    if failures >= CHECK_AFTER_FAILURES {
                        failures = 0;
                        self.check_membership(url, token);
                    }
                }
            }
            if stop.load(Relaxed) {
                return;
            }
            *lock(&self.0.clock) = Clock::default();
            self.set(|state| {
                (state.connection, state.clock_synced) = (Connection::Connecting, false)
            });
            let wait = backoff / 2 + fastrand::u64(0..=backoff);
            backoff = (backoff * 2).min(30_000);
            let until = Instant::now() + Duration::from_millis(wait);
            while Instant::now() < until && !stop.load(Relaxed) {
                thread::sleep(Duration::from_millis(100));
            }
        }
    }

    /// After failing to connect a few times: the party may be over, or we may be out of it.
    fn check_membership(&self, url: &str, token: &str) {
        let http = url
            .replacen("ws", "http", 1)
            .replacen("/ws/parties/", "/api/parties/", 1);
        let Ok(response) = agent()
            .get(http)
            .header("Authorization", format!("Bearer {token}"))
            .call()
        else {
            return;
        };
        let status = response.status().as_u16();
        if status == 401 || status == 404 {
            self.leave();
            let why = if status == 404 {
                "That party has ended."
            } else {
                "You’re no longer in this party."
            };
            self.set(|state| state.error = Some(why.into()));
        }
    }

    fn talk(&self, mut socket: Socket, outgoing: &Receiver<String>, stop: &AtomicBool) {
        let started = Instant::now();
        let (mut pinged, mut reported) = (0u32, Instant::now());
        let mut last_ping = Instant::now() - PING_EVERY;
        while !stop.load(Relaxed) {
            // Four quick pings to set the clock, then one every 15 s.
            let quick =
                pinged < 4 && started.elapsed() >= Duration::from_millis(300 * u64::from(pinged));
            if quick || last_ping.elapsed() >= PING_EVERY {
                (pinged, last_ping) = (pinged + 1, Instant::now());
                let _ = socket.send(Message::text(
                    json!({ "type": "ping", "clientMs": local_ms() }).to_string(),
                ));
            }
            if reported.elapsed() >= REPORT_EVERY {
                reported = Instant::now();
                let playing = lock(&self.0.state).playback.is_playing;
                if let Some(position) = self.position() {
                    let report =
                        json!({ "type": "report", "positionMs": position, "isPlaying": playing });
                    let _ = socket.send(Message::text(report.to_string()));
                }
            }
            loop {
                match outgoing.try_recv() {
                    Ok(frame) => {
                        if socket.send(Message::text(frame)).is_err() {
                            return;
                        }
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                }
            }
            match socket.read() {
                Ok(Message::Text(text)) => self.on_frame(&text),
                Ok(Message::Close(_)) => return,
                Ok(_) => {}
                Err(tungstenite::Error::Io(e))
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(_) => return,
            }
        }
        let _ = socket.close(None);
    }

    fn on_frame(&self, text: &str) {
        let received = local_ms();
        let Ok(frame) = serde_json::from_str::<Value>(text) else {
            return;
        };
        match frame["type"].as_str().unwrap_or_default() {
            "welcome" => self.on_welcome(&frame),
            "pong" => self.on_pong(&frame, received),
            "state" => self.on_state(&frame),
            "queue" => self.on_queue(&frame),
            "members" => self.on_members(&frame),
            "activity" => self.on_activity(&frame, received),
            "error" => self.on_error(&frame),
            "bye" => self.on_bye(&frame),
            _ => {}
        }
    }

    /// The whole party, on joining.
    fn on_welcome(&self, frame: &Value) {
        let Some(party) = read::<Snapshot>(&frame["party"]) else {
            return;
        };
        let you: Option<Member> = read(&frame["you"]);
        self.set(|state| {
            if !party.code.is_empty() {
                state.code = Some(party.code);
            }
            state.you = you.or(state.you.take());
            (state.members, state.max_members, state.host_only_control) =
                (party.members, party.max_members, party.host_only_control);
            (state.playback, state.queue, state.connection, state.error) =
                (party.playback, party.queue, Connection::Live, None);
        });
    }

    /// The answer to a ping, which sets the shared clock.
    fn on_pong(&self, frame: &Value, received: i64) {
        let (Some(sent), Some(server)) = (frame["clientMs"].as_f64(), frame["serverMs"].as_f64())
        else {
            return;
        };
        let trip = {
            let mut clock = lock(&self.0.clock);
            clock.record(sent as i64, server as i64, received);
            clock.round_trip
        };
        self.set(|state| (state.clock_synced, state.round_trip_ms) = (true, trip));
    }

    /// What is playing. An older message is ignored.
    fn on_state(&self, frame: &Value) {
        let Some(playback) = read::<Playback>(&frame["playback"]) else {
            return;
        };
        let mut stale_queue = false;
        self.set(|state| {
            if playback.seq >= state.playback.seq {
                stale_queue = playback.queue_seq != state.queue.seq;
                state.playback = playback;
            }
        });
        if stale_queue {
            self.send(&json!({ "type": "syncQueue" }));
        }
    }

    fn on_queue(&self, frame: &Value) {
        let Some(queue) = read::<PartyQueue>(&frame["queue"]) else {
            return;
        };
        self.set(|state| {
            if queue.seq >= state.queue.seq {
                state.queue = queue;
            }
        });
    }

    /// Who is here now, and the room's rules.
    fn on_members(&self, frame: &Value) {
        let members: Vec<Member> = read(&frame["members"]).unwrap_or_default();
        self.set(|state| {
            let mine = state.you.as_ref().and_then(|you| {
                let found = members.iter().find(|m| m.member_id == you.member_id);
                found.cloned()
            });
            state.you = mine.or(state.you.take());
            state.max_members = frame["maxMembers"].as_i64().unwrap_or(state.max_members);
            state.host_only_control = frame["hostOnlyControl"]
                .as_bool()
                .unwrap_or(state.host_only_control);
            state.members = members;
        });
    }

    /// "Alex skipped a song", newest first.
    fn on_activity(&self, frame: &Value, received: i64) {
        let text = |key: &str| frame[key].as_str().unwrap_or_default().to_owned();
        let entry = Activity {
            action: text("action"),
            by: text("by"),
            at_ms: frame["atMs"].as_i64().unwrap_or(received),
            detail: text("detail"),
        };
        if !entry.action.is_empty() && !entry.by.is_empty() {
            self.set(|state| {
                state.activity.insert(0, entry);
                state.activity.truncate(MOST_ACTIVITY);
            });
        }
    }

    fn on_error(&self, frame: &Value) {
        let reason = frame["error"].as_str().unwrap_or_default().to_owned();
        let message = frame["message"]
            .as_str()
            .map_or(reason.clone(), str::to_owned);
        if reason == "bad_token" || reason == "no_such_party" {
            self.leave();
        }
        self.set(|state| state.error = Some(message));
    }

    /// The server is removing us. A kick is remembered, so we do not rejoin.
    fn on_bye(&self, frame: &Value) {
        let kicked = frame["reason"] == "kicked";
        if let (true, Some(code)) = (kicked, self.state().code) {
            lock(&self.0.kicked).insert(code, Instant::now());
        }
        self.leave();
        if kicked {
            self.set(|state| state.error = Some("The host removed you from the party.".into()));
        }
    }
}

type Socket = tungstenite::WebSocket<MaybeTlsStream<TcpStream>>;

/// The party's socket, with the token in the protocols as version 2 sends it, and reads that
/// give up after a moment so there is time to send.
fn open(url: &str, token: &str) -> anyhow::Result<Socket> {
    let mut request = url.into_client_request()?;
    let protocols = HeaderValue::from_str(&format!("ciel.v1, ciel.token.{token}"))?;
    request
        .headers_mut()
        .insert("Sec-WebSocket-Protocol", protocols);
    let (socket, _) = tungstenite::connect(request)?;
    let wait = Some(Duration::from_millis(100));
    match socket.get_ref() {
        MaybeTlsStream::Plain(stream) => stream.set_read_timeout(wait)?,
        MaybeTlsStream::Rustls(stream) => stream.get_ref().set_read_timeout(wait)?,
        _ => {}
    }
    Ok(socket)
}
