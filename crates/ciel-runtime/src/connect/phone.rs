//! What a connected phone does for the computer: finds lyrics and fetches add-on
//! addresses.

use std::{
    collections::{HashMap, HashSet},
    sync::{
        Mutex, PoisonError,
        mpsc::{Sender, channel},
    },
    thread,
    time::Duration,
};

use ciel_core::{
    addons::{relayed_by, verify::Enrolment},
    connect::{
        lyrics,
        protocol::{ConnectAddon, Message, is_portable},
    },
    lyrics::{Found, Query},
};

use super::Session;

const LYRICS_WAIT: Duration = Duration::from_secs(12);
const RELAY_WAIT: Duration = Duration::from_secs(45);
const APPROVE_WAIT: Duration = Duration::from_secs(30);

#[derive(Default)]
struct Phones {
    /// Answers waited for, by the id they carry.
    waiting: HashMap<String, Sender<Message>>,
    /// Each phone's addons, once it said which; asked once a link, again after it reconnects.
    addons: HashMap<String, Vec<ConnectAddon>>,
    asked: HashSet<String>,
    /// The phones that fetch addresses for the computer.
    relaying: HashSet<String>,
}

static PHONES: Mutex<Option<Phones>> = Mutex::new(None);

fn with<T>(work: impl FnOnce(&mut Phones) -> T) -> T {
    let mut phones = PHONES.lock().unwrap_or_else(PoisonError::into_inner);
    work(phones.get_or_insert_with(Phones::default))
}

/// Called with every message from a phone.
pub fn heard(session: &Session, from: &str, message: &Message) {
    if with(|p| p.asked.insert(from.to_owned())) {
        session.devices.send(from, Message::AddonsRequest);
    }
    let id = match message {
        Message::Lyrics { id, .. }
        | Message::AddonRelayResponse { id, .. }
        | Message::AddonEnrollResponse { id, .. } => id,
        Message::Addons {
            addons,
            relay_version,
        } => {
            // All of them, to list; a phone too old to relay relays none.
            let relays = relay_version.unwrap_or(0) >= 1;
            let addons = addons.iter().map(|a| ConnectAddon {
                relay_enabled: relays && a.relay_enabled,
                ..a.clone()
            });
            let addons = addons.collect();
            with(|p| {
                p.addons.insert(from.to_owned(), addons);
                if relays {
                    p.relaying.insert(from.to_owned());
                }
            });
            // A newer phone can also approve this computer for protected addons.
            let approves = relay_version.unwrap_or(0) >= 2;
            if approves && !session.devices.online.servers.verify.paired() {
                let (session, peer) = (session.clone(), from.to_owned());
                thread::spawn(move || enrol(&session, &peer));
            }
            return;
        }
        _ => return,
    };
    if let Some(waiting) = with(|p| p.waiting.remove(id)) {
        let _ = waiting.send(message.clone());
    }
}

/// The addons a phone said it has, to list beside it.
pub fn addons_of(peer: &str) -> Vec<ConnectAddon> {
    with(|p| p.addons.get(peer).cloned().unwrap_or_default())
}

/// Forgets the phones no longer linked, so one that comes back is asked for its addons again.
pub fn keep_only(connected: &[String]) {
    with(|p| {
        p.asked.retain(|peer| connected.contains(peer));
        p.addons.retain(|peer, _| connected.contains(peer));
        p.relaying.retain(|peer| connected.contains(peer));
    });
}

/// Asks one phone and waits for its answer, carrying `id`.
fn ask(
    session: &Session,
    peer: &str,
    id: String,
    message: Message,
    wait: Duration,
) -> Option<Message> {
    let (send, receive) = channel();
    with(|p| p.waiting.insert(id.clone(), send));
    let answer = match session.devices.send(peer, message) {
        true => receive.recv_timeout(wait).ok(),
        false => None,
    };
    with(|p| p.waiting.remove(&id));
    answer
}

/// Has a phone approve this computer's key, as version 2's `enrollFromPhone` does.
fn enrol(session: &Session, peer: &str) {
    session.devices.online.servers.verify.enrol(|asked| {
        let Enrolment {
            challenge,
            public_key,
            signature,
            child_id,
        } = asked;
        let id = format!("{:032x}", fastrand::u128(..));
        let message = Message::AddonEnrollRequest {
            id: id.clone(),
            challenge,
            public_key,
            signature,
            child_id,
        };
        match ask(session, peer, id, message, APPROVE_WAIT)? {
            Message::AddonEnrollResponse {
                token: Some(token),
                expires_at: Some(expires),
                ..
            } => Some((token, expires as i64)),
            _ => None,
        }
    });
}

/// The song's lyrics from the phone being used, or the first connected: None when
/// there is no phone, it has none, or it took too long.
pub fn lyrics_of(session: &Session, query: &Query) -> Option<Found> {
    let connected = session.devices.connected();
    let remote = session.remote().filter(|r| connected.contains(r));
    let peer = remote.or_else(|| connected.into_iter().next())?;
    if !is_portable(&query.id) {
        return None;
    }
    let message = Message::LyricsRequest {
        id: query.id.clone(),
        title: query.title.clone(),
        artist: query.artist.clone(),
        duration_ms: (query.seconds * 1000.0) as i64,
        album: query.album.clone(),
    };
    match ask(session, &peer, query.id.clone(), message, LYRICS_WAIT)? {
        Message::Lyrics {
            found: true,
            source,
            lines,
            ..
        } => lyrics::found(source.as_deref(), lines),
        _ => None,
    }
}

/// An addon address fetched by a phone that has that addon and lets it be relayed.
pub fn relay(session: &Session, url: &str) -> Option<(u16, String)> {
    let peers: Vec<String> = with(|p| {
        let has = |addons: &Vec<ConnectAddon>| {
            let relays = |a: &&ConnectAddon| a.relay_enabled && a.kind != "module";
            addons
                .iter()
                .filter(relays)
                .any(|a| relayed_by(url, &a.url))
        };
        // Signatures need no addon of the phone's own.
        if relayed_by(url, "https://signature.ciel.party") {
            return p.relaying.iter().cloned().collect();
        }
        let own = p.addons.iter().filter(|(_, addons)| has(addons));
        own.map(|(peer, _)| peer.clone()).collect()
    });
    let connected = session.devices.connected();
    let mut last = None;
    for peer in peers.iter().filter(|peer| connected.contains(peer)) {
        let id = format!("{:032x}", fastrand::u128(..));
        let message = Message::AddonRelayRequest {
            id: id.clone(),
            url: url.to_owned(),
        };
        if let Some(Message::AddonRelayResponse { status, body, .. }) =
            ask(session, peer, id, message, RELAY_WAIT)
            && (100..600).contains(&status)
            && body.len() <= 4_000_000
        {
            // A refusal may be this phone's alone, so the next one is asked.
            let settled = !matches!(status, 401 | 403 | 429 | 500..);
            last = Some((status, body));
            if settled {
                break;
            }
        }
    }
    last
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phone_that_comes_back_is_asked_again() {
        with(|p| {
            p.asked.extend(["gone".into(), "here".into()]);
            p.addons.insert("gone".into(), Vec::new());
        });
        keep_only(&["here".into()]);
        with(|p| {
            assert!(p.asked.contains("here") && !p.asked.contains("gone"));
            assert!(!p.addons.contains_key("gone"));
            // Asking again is `heard` finding it missing from `asked`.
            assert!(p.asked.insert("gone".into()));
        });
    }
}
