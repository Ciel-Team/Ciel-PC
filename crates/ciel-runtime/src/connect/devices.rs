//! The paired phones: each one on this network is kept connected. A pairing is an id and
//! a key, never an address, so the phone is found again each time (by mDNS, its last
//! address and the default gateway).

use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc, Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::Sender,
    },
    thread,
    time::{Duration, Instant},
};

use base64::{Engine, prelude::BASE64_STANDARD};
use ciel_core::connect::{
    discovery::{self, Found},
    link::{HandshakeError, Own, greet},
    protocol::{ConnectTrack, DEFAULT_PORT, Message, State},
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::bond::{Bond, SETTLING_MS};
use crate::online::Online;

const SCAN_EVERY: Duration = Duration::from_secs(12);

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Paired {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) platform: String,
    pub(super) form: String,
    /// Base64, 32 bytes.
    pub(super) key: String,
    pub(super) paired_at: i64,
    pub(super) host: Option<String>,
    pub(super) port: Option<u16>,
    /// Its id in Ciel Link, once the two halves are joined.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) link: Option<String>,
}

/// A phone as it is now: met on the network, connected, and what it plays.
#[derive(Clone, Default)]
pub struct Live {
    pub found: Option<Found>,
    pub name: Option<String>,
    pub out: Option<Sender<Message>>,
    pub state: Option<(State, Instant)>,
    pub queue: Option<(Vec<ConnectTrack>, i64)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pairing {
    pub id: String,
    pub name: String,
    pub code: String,
    /// connecting, waiting, paired, declined or failed.
    pub status: &'static str,
    pub message: String,
}

#[derive(Default)]
pub struct Book {
    pub(super) paired: Vec<Paired>,
    pub live: HashMap<String, Live>,
    pub pairing: Option<Pairing>,
    pub(super) cancel: Arc<AtomicBool>,
    dialling: HashSet<String>,
}

/// A phone for the page: paired, found, or both.
pub struct Device {
    pub id: String,
    pub name: String,
    pub paired: bool,
    pub connected: bool,
    pub state: Option<State>,
    pub link: Option<String>,
}

type Heard = Arc<dyn Fn(&str, Message) + Send + Sync>;

#[derive(Clone)]
pub struct Devices {
    pub(super) online: Online,
    pub book: Arc<Mutex<Book>>,
    pub own: Arc<Mutex<Own>>,
    enabled: Arc<AtomicBool>,
    pub(super) changed: Arc<dyn Fn() + Send + Sync>,
    pub(super) heard: Arc<Mutex<Option<Heard>>>,
    pub(super) bond: Arc<OnceLock<Box<dyn Bond>>>,
}

pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Devices {
    pub fn open(online: &Online, changed: impl Fn() + Send + Sync + 'static) -> Self {
        // Version 2's own file and shape, so phones it paired stay paired.
        let mut store = online.store();
        let field = |key: &str| store.connect.get(key).cloned().unwrap_or_default();
        let mut saved = json!({ "deviceId": field("deviceId"), "name": field("name"), "form": field("form"), "enabled": field("enabled"), "phones": field("phones") });
        if saved["deviceId"].as_str().is_none() {
            saved["deviceId"] = json!(format!("{:024x}", fastrand::u128(..) >> 32));
            store.connect.set("deviceId", saved["deviceId"].clone());
        }
        drop(store);
        let phones = match (
            saved["phones"]["sealed"].as_bool(),
            saved["phones"]["data"].as_str(),
        ) {
            (Some(true), Some(data)) => online.unseal(data),
            (Some(false), Some(data)) => Some(data.to_owned()),
            _ => None,
        };
        let paired: Vec<Paired> = phones
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let paired = paired
            .into_iter()
            .filter(|p| BASE64_STANDARD.decode(&p.key).is_ok_and(|k| k.len() == 32))
            .collect();
        let name = saved["name"].as_str().map_or_else(
            || std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Ciel".into()),
            str::to_owned,
        );
        let form = saved["form"]
            .as_str()
            .filter(|f| ["laptop", "desktop"].contains(f));
        Self {
            online: online.clone(),
            book: Arc::new(Mutex::new(Book {
                paired,
                ..Book::default()
            })),
            own: Arc::new(Mutex::new(Own {
                id: saved["deviceId"].as_str().unwrap_or_default().to_owned(),
                name,
                form: form.unwrap_or("laptop").to_owned(),
                app: env!("CARGO_PKG_VERSION").into(),
            })),
            enabled: Arc::new(AtomicBool::new(saved["enabled"].as_bool() != Some(false))),
            changed: Arc::new(changed),
            heard: Arc::default(),
            bond: Arc::default(),
        }
    }

    /// Who this computer is to phones now: the name and form can change while it runs.
    pub fn own(&self) -> Own {
        lock(&self.own).clone()
    }

    /// A blank name goes back to the computer's own, as version 2's.
    pub fn rename(&self, name: &str) {
        let name = name.trim().chars().take(60).collect::<String>();
        let saved = if name.is_empty() {
            serde_json::Value::Null
        } else {
            json!(name)
        };
        lock(&self.own).name = match name.is_empty() {
            true => std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Ciel".into()),
            false => name,
        };
        self.save_setting("name", saved);
    }

    pub fn set_form(&self, form: &str) {
        if ["laptop", "desktop"].contains(&form) {
            lock(&self.own).form = form.to_owned();
            self.save_setting("form", json!(form));
        }
    }

    pub fn enabled(&self) -> bool {
        self.enabled.load(Relaxed)
    }

    /// Looks for phones every 12 s while Connect is on; `heard` gets what they say.
    pub fn run(&self, heard: impl Fn(&str, Message) + Send + Sync + 'static) {
        *lock(&self.heard) = Some(Arc::new(heard));
        let devices = self.clone();
        thread::spawn(move || {
            loop {
                if devices.enabled() {
                    devices.scan();
                }
                thread::sleep(SCAN_EVERY);
            }
        });
    }

    pub fn set_enabled(&self, on: bool) {
        self.enabled.store(on, Relaxed);
        self.save_setting("enabled", json!(on));
        if on {
            let devices = self.clone();
            thread::spawn(move || devices.scan());
        } else {
            let mut book = lock(&self.book);
            book.live.clear();
            book.cancel.store(true, Relaxed);
            book.pairing = None;
        }
        (self.changed)();
    }

    fn save_setting(&self, key: &str, value: serde_json::Value) {
        self.online.store().connect.set(key, value);
    }

    pub(super) fn save_phones(&self, paired: &[Paired]) {
        let text = serde_json::to_string(paired).unwrap_or_default();
        match self.online.seal(&text) {
            Ok(sealed) => self.save_setting("phones", json!({ "sealed": true, "data": sealed })),
            Err(problem) => eprintln!("connect: the pairings can’t be saved: {problem:#}"),
        }
    }

    pub fn list(&self) -> Vec<Device> {
        let book = lock(&self.book);
        let mut ids: Vec<&String> = book.paired.iter().map(|p| &p.id).collect();
        ids.extend(
            book.live
                .keys()
                .filter(|id| !book.paired.iter().any(|p| &p.id == *id)),
        );
        ids.into_iter()
            .map(|id| {
                let paired = book.paired.iter().find(|p| &p.id == id);
                let live = book.live.get(id);
                let name = paired
                    .map(|p| p.name.clone())
                    .or_else(|| live.and_then(|l| l.name.clone()));
                Device {
                    id: id.clone(),
                    name: name.unwrap_or_else(|| "Phone".into()),
                    paired: paired.is_some(),
                    connected: live.is_some_and(|l| l.out.is_some()),
                    state: live.and_then(|l| l.state.as_ref().map(|(state, _)| state.clone())),
                    link: paired.and_then(|p| p.link.clone()),
                }
            })
            .collect()
    }

    pub fn send(&self, id: &str, message: Message) -> bool {
        let book = lock(&self.book);
        book.live
            .get(id)
            .and_then(|live| live.out.as_ref())
            .is_some_and(|out| out.send(message).is_ok())
    }

    pub fn connected(&self) -> Vec<String> {
        lock(&self.book)
            .live
            .iter()
            .filter(|(_, live)| live.out.is_some())
            .map(|(id, _)| id.clone())
            .collect()
    }

    pub fn forget(&self, id: &str) {
        let mut book = lock(&self.book);
        let link = book.paired.iter().find(|p| p.id == id);
        let link = link.and_then(|p| p.link.clone());
        book.paired.retain(|p| p.id != id);
        book.live.remove(id);
        let paired = book.paired.clone();
        drop(book);
        self.save_phones(&paired);
        self.release(link);
        (self.changed)();
    }

    pub(super) fn scan(&self) {
        let (mdns, gateways) = (
            discovery::browse(Duration::from_millis(1500)),
            discovery::gateways(),
        );
        let mut candidates: Vec<(Found, Duration)> = mdns
            .into_iter()
            .map(|f| (f, Duration::from_secs(3)))
            .collect();
        let quick = Duration::from_millis(1500);
        for phone in &lock(&self.book).paired {
            if let Some(host) = phone.host.clone().filter(|_| {
                !candidates
                    .iter()
                    .any(|(c, _)| c.id.as_ref() == Some(&phone.id))
            }) {
                let port = phone.port.unwrap_or(DEFAULT_PORT);
                candidates.push((
                    Found {
                        id: Some(phone.id.clone()),
                        name: Some(phone.name.clone()),
                        host,
                        port,
                    },
                    quick,
                ));
            }
        }
        for host in gateways {
            if !candidates.iter().any(|(c, _)| c.host == host) {
                candidates.push((
                    Found {
                        id: None,
                        name: None,
                        host,
                        port: DEFAULT_PORT,
                    },
                    quick,
                ));
            }
        }
        let dials: Vec<_> = candidates
            .into_iter()
            .map(|(found, wait)| {
                let devices = self.clone();
                thread::spawn(move || devices.consider(found, wait))
            })
            .collect();
        for dial in dials {
            let _ = dial.join();
        }
        (self.changed)();
    }

    /// Says hello: resumes a paired phone, lists any other.
    fn consider(&self, found: Found, wait: Duration) {
        let address = format!("{}:{}", found.host, found.port);
        {
            let mut book = lock(&self.book);
            let connected = found
                .id
                .as_ref()
                .is_some_and(|id| book.live.get(id).is_some_and(|l| l.out.is_some()));
            if connected || !book.dialling.insert(address.clone()) {
                return;
            }
        }
        let _ = self.dial(found, wait);
        lock(&self.book).dialling.remove(&address);
    }

    fn dial(&self, found: Found, wait: Duration) -> Result<(), HandshakeError> {
        let greeting = greet(&found.host, found.port, &self.own(), wait)?;
        let id = greeting.hello.id.clone();
        let found = Found {
            id: Some(id.clone()),
            name: Some(greeting.hello.name.clone()),
            ..found
        };
        let mut book = lock(&self.book);
        let live = book.live.entry(id.clone()).or_default();
        (live.found, live.name) = (Some(found.clone()), Some(greeting.hello.name.clone()));
        if live.out.is_some() || !self.enabled() {
            greeting.close();
            return Ok(());
        }
        let Some(phone) = book.paired.iter().find(|p| p.id == id).cloned() else {
            greeting.close();
            return Ok(());
        };
        if greeting.hello.known != Some(true) {
            let settling = chrono::Utc::now().timestamp_millis() - phone.paired_at < SETTLING_MS;
            if settling {
                greeting.close();
                return Ok(());
            }
            // The phone forgot this computer: so does this computer.
            book.paired.retain(|p| p.id != id);
            let paired = book.paired.clone();
            drop(book);
            self.save_phones(&paired);
            self.release(phone.link);
            greeting.close();
            return Ok(());
        }
        drop(book);
        let key: [u8; 32] = BASE64_STANDARD
            .decode(&phone.key)
            .ok()
            .and_then(|k| k.try_into().ok())
            .ok_or(HandshakeError::Unpaired)?;
        let link = greeting.resume(&key, &self.own())?;
        self.attach(&id, link, &found);
        Ok(())
    }
}
