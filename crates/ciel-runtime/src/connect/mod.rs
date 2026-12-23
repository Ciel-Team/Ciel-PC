//! Ciel Connect: the phones found and paired, and the music between them and this computer.

mod bond;
mod control;
mod devices;
mod live;
mod pairing;
mod phone;
mod remote;
mod session;

use std::{
    sync::{Arc, OnceLock},
    thread,
};

use ciel_core::{
    connect::protocol::{ConnectAddon, Control, Message, is_portable},
    link::{Device as Linked, Peer},
    lyrics::{Found, Query},
};
use tokio::sync::watch;

pub(crate) use self::bond::Bond;
use self::devices::Devices;
pub use self::session::Session;
use crate::{online::Online, player::Player};

/// Everything the Devices menu and Settings › Connect to Phone show.
#[derive(Clone, Default, PartialEq)]
pub struct View {
    pub enabled: bool,
    pub name: String,
    pub form: String,
    /// The phone the music is playing on, if one is.
    pub remote: Option<String>,
    /// Paired ones first.
    pub devices: Vec<Device>,
    pub pairing: Option<Pairing>,
    /// Counts the phone's likes, so this computer's are reloaded.
    pub stars: u32,
}

#[derive(Clone, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub paired: bool,
    pub connected: bool,
    pub song: Option<String>,
    pub playing: bool,
    pub addons: Vec<PhoneAddon>,
    /// Its id in Ciel Link, for files and libraries.
    pub link: Option<String>,
}

/// An add-on a paired phone has.
#[derive(Clone, PartialEq)]
pub struct PhoneAddon {
    pub url: String,
    pub name: String,
    pub added: bool,
    pub phone_only: bool,
}

#[derive(Clone, PartialEq)]
pub struct Pairing {
    pub id: String,
    pub name: String,
    pub code: String,
    /// `connecting`, `waiting`, `declined` or `failed`.
    pub status: &'static str,
    pub message: String,
}

#[derive(Clone)]
pub struct Connect {
    session: Session,
    view: watch::Receiver<View>,
    say: Arc<watch::Sender<View>>,
    notices: watch::Receiver<(u64, String)>,
}

/// One add-on under two spellings of its address: with its manifest named, or a last slash.
fn same_addon(a: &str, b: &str) -> bool {
    let base = |url: &str| {
        url.trim_end_matches("/manifest.json")
            .trim_end_matches('/')
            .to_owned()
    };
    base(a) == base(b)
}

fn show(say: &watch::Sender<View>, session: &Session) {
    let connected = session.devices.connected();
    session.gone(&connected);
    phone::keep_only(&connected);
    let own = session.devices.own();
    let ours: Vec<String> = (session.devices.online.addons().into_iter())
        .map(|addon| addon.base_url)
        .collect();
    let mut devices: Vec<Device> = (session.devices.list().into_iter())
        .map(|device| {
            let state = device.state.filter(|state| state.active);
            let addons = phone::addons_of(&device.id).into_iter();
            let addons = addons.map(|addon| PhoneAddon {
                added: ours.iter().any(|known| same_addon(known, &addon.url)),
                phone_only: addon.kind == "module",
                url: addon.url,
                name: addon.name,
            });
            Device {
                playing: state.as_ref().is_some_and(|state| state.playing),
                song: state.and_then(|state| state.track).map(|track| track.title),
                addons: addons.collect(),
                id: device.id,
                name: device.name,
                paired: device.paired,
                connected: device.connected,
                link: device.link,
            }
        })
        .collect();
    devices.sort_by_key(|device| !device.paired);
    let pairing = (session.devices.book.lock().ok()).and_then(|book| book.pairing.clone());
    let pairing = pairing.map(|p| Pairing {
        id: p.id,
        name: p.name,
        code: p.code,
        status: p.status,
        message: p.message,
    });
    let remote = session.remote();
    say.send_modify(|view| {
        *view = View {
            enabled: session.devices.enabled(),
            name: own.name,
            form: own.form,
            remote,
            devices,
            pairing,
            stars: view.stars,
        };
    });
}

impl Connect {
    /// What phones call this computer.
    pub fn name(&self) -> String {
        self.view.borrow().name.clone()
    }

    /// Ready, but looking for no phone until `start`.
    pub(crate) fn new(online: &Online, player: &Arc<Player>) -> Self {
        let (say, view) = watch::channel(View::default());
        let say = Arc::new(say);
        let shown: Arc<OnceLock<Session>> = Arc::default();
        let devices = Devices::open(online, {
            let (shown, say) = (shown.clone(), say.clone());
            move || {
                if let Some(session) = shown.get() {
                    show(&say, session);
                }
            }
        });
        let (notify, notices) = watch::channel((0, String::new()));
        let session = Session::new(devices, player.clone(), move |text| {
            notify.send_modify(|notice| *notice = (notice.0 + 1, text));
        });
        let _ = shown.set(session.clone());
        show(&say, &session);
        Self {
            session,
            view,
            say,
            notices,
        }
    }

    /// Starts looking for phones and listening to them; call once.
    pub fn start(&self) {
        let relaying = self.session.clone();
        let _ = ciel_core::addons::RELAY.set(Box::new(move |url| phone::relay(&relaying, url)));
        let (heard, say) = (self.session.clone(), self.say.clone());
        self.session.devices.run(move |from, message| {
            phone::heard(&heard, from, &message);
            match &message {
                Message::Link { id, name, port } => {
                    heard.devices.bonded(from, id, name, *port);
                    show(&say, &heard);
                }
                // The phone's star: the same song here follows it.
                Message::Favorite { .. } => say.send_modify(|view| view.stars += 1),
                Message::AddonsRequest => {
                    let addons = heard.devices.online.addons().into_iter();
                    let addons = addons.map(|addon| ConnectAddon {
                        url: addon.base_url,
                        name: addon.label,
                        kind: "addon".into(),
                        relay_enabled: false,
                    });
                    heard.devices.send(
                        from,
                        Message::Addons {
                            addons: addons.collect(),
                            relay_version: None,
                        },
                    );
                }
                _ => {}
            }
            let refresh = matches!(message, Message::State(_) | Message::Queue { .. })
                && heard.remote().as_deref() == Some(from);
            heard.heard(from, message);
            if refresh {
                show(&say, &heard);
            }
        });
        self.session.run();
    }

    /// Joins Ciel Link's half of a pairing to this one; call before `start`.
    pub(crate) fn bind(&self, bond: Box<dyn Bond>) {
        let _ = self.session.devices.bond.set(bond);
    }

    /// This computer as Connect knows it, for a phone pairing over Link.
    pub(crate) fn peer(&self) -> Peer {
        let own = self.session.devices.own();
        Peer {
            id: own.id,
            name: own.name,
            platform: std::env::consts::OS.into(),
            form: own.form,
        }
    }

    /// Pairs a phone that just paired over Link.
    pub(crate) fn remember(&self, phone: &Linked) {
        self.session.devices.remember(phone);
        self.refresh();
    }

    pub(crate) fn session(&self) -> &Session {
        &self.session
    }

    /// Connect as it is, and each time it changes.
    pub fn watch(&self) -> watch::Receiver<View> {
        self.view.clone()
    }

    /// What Connect has to say, numbered so that the same words twice are heard twice.
    pub fn notices(&self) -> watch::Receiver<(u64, String)> {
        self.notices.clone()
    }

    /// A connected phone's own lyrics for a song. Waits for it, so call it off the window.
    pub fn lyrics(&self, query: &Query) -> Option<Found> {
        phone::lyrics_of(&self.session, query)
    }

    fn refresh(&self) {
        show(&self.say, &self.session);
    }

    pub fn rename(&self, name: &str) {
        self.session.devices.rename(name);
        self.refresh();
    }

    /// `laptop` or `desktop`: the icon phones show for this computer.
    pub fn set_form(&self, form: &str) {
        self.session.devices.set_form(form);
        self.refresh();
    }

    pub fn set_enabled(&self, on: bool) {
        self.session.devices.set_enabled(on);
    }

    /// Looks for phones now.
    pub fn rescan(&self) {
        let devices = self.session.devices.clone();
        thread::spawn(move || {
            if devices.enabled() {
                devices.scan();
            }
        });
    }

    pub fn pair(&self, id: &str) {
        self.session.devices.pair(id);
    }

    pub fn cancel_pairing(&self) {
        self.session.devices.cancel_pairing();
    }

    pub fn forget(&self, id: &str) {
        self.session.devices.forget(id);
    }

    pub fn play_on(&self, id: &str) {
        self.session.play_on(id);
        self.refresh();
    }

    pub fn take_back(&self) {
        self.session.take_back();
        self.refresh();
    }

    /// `play-pause`, `next` or `previous`, to the phone that is playing.
    pub fn control(&self, action: &str) {
        let view = self.view.borrow();
        let remote = view
            .devices
            .iter()
            .find(|d| Some(&d.id) == view.remote.as_ref());
        let action = match action {
            "play-pause" if remote.is_some_and(|d| d.playing) => "pause",
            "play-pause" => "play",
            other => other,
        };
        self.session.control(Control::new(action));
    }

    /// A star tapped here repaints the phone's at once.
    pub fn tell_liked(&self, id: &str, liked: bool) {
        if !is_portable(id) {
            return;
        }
        for peer in self.session.devices.connected() {
            let favorite = Message::Favorite {
                id: id.to_owned(),
                liked,
            };
            self.session.devices.send(&peer, favorite);
        }
    }
}
