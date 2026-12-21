//! Ciel Connect: the Devices page, the phones kept connected, and the music between them.

mod control;
mod devices;
mod live;
mod pairing;
pub mod phone;
mod session;

use std::sync::{Arc, OnceLock};

use ciel_core::connect::protocol::{ConnectAddon, Control, Message, is_portable};
use slint::{ComponentHandle, ModelRc, VecModel, Weak};

use self::devices::Devices;
pub use self::session::Session;
use super::Screen;
use crate::{
    App, Connect as Page, ConnectDevice, Music, PhoneAddon, Toast, online::Online, player::Player,
};

fn show(window: &Weak<App>, session: &Session) {
    let devices = session.devices.list();
    let connected = session.devices.connected();
    session.gone(&connected);
    phone::keep_only(&connected);
    let remote = session.remote();
    let pairing = session
        .devices
        .book
        .lock()
        .map(|book| book.pairing.clone())
        .unwrap_or_default();
    let enabled = session.devices.enabled();
    let own = session.devices.own();
    let ours: Vec<String> = session
        .devices
        .online
        .addons()
        .into_iter()
        .map(|a| a.base_url)
        .collect();
    let _ = window.upgrade_in_event_loop(move |app| {
        let page = app.global::<Page>();
        page.set_enabled(enabled);
        page.set_name(own.name.into());
        page.set_form(own.form.into());
        let playing = remote
            .as_ref()
            .and_then(|id| devices.iter().find(|d| &d.id == id))
            .and_then(|d| d.state.clone());
        let track = playing
            .as_ref()
            .and_then(|state| state.track.clone())
            .unwrap_or_default();
        page.set_remote(remote.clone().unwrap_or_default().into());
        page.set_remote_title(track.title.into());
        page.set_remote_artist(track.artist.unwrap_or_default().into());
        page.set_remote_playing(playing.is_some_and(|state| state.playing));
        let mut devices = devices;
        devices.sort_by_key(|device| !device.paired);
        let paired = devices.iter().filter(|device| device.paired).count();
        let rows: Vec<ConnectDevice> = devices
            .into_iter()
            .map(|device| {
                let state = device.state.filter(|state| state.active);
                let song = state
                    .and_then(|state| state.track)
                    .map(|t| t.title)
                    .unwrap_or_default();
                ConnectDevice {
                    addons: phone_addons(&device.id, &ours),
                    id: device.id.into(),
                    name: device.name.into(),
                    paired: device.paired,
                    connected: device.connected,
                    song: song.into(),
                }
            })
            .collect();
        page.set_devices(ModelRc::new(VecModel::from(rows)));
        page.set_paired_count(paired as i32);
        let pairing = pairing.unwrap_or_default();
        page.set_pairing_name(pairing.name.into());
        page.set_pairing_code(pairing.code.into());
        page.set_pairing_status(pairing.status.into());
        page.set_pairing_problem(pairing.message.into());
    });
}

/// A phone's addons as its row lists them: added here already, or only the phone's.
fn phone_addons(peer: &str, ours: &[String]) -> ModelRc<PhoneAddon> {
    let rows = phone::addons_of(peer).into_iter().map(|addon| PhoneAddon {
        added: ours.iter().any(|known| same_addon(known, &addon.url)),
        phone_only: addon.kind == "module",
        url: addon.url.into(),
        name: addon.name.into(),
    });
    ModelRc::new(VecModel::from(rows.collect::<Vec<_>>()))
}

/// One addon under two spellings of its address: with its manifest named, or a last slash.
fn same_addon(a: &str, b: &str) -> bool {
    let base = |url: &str| {
        url.trim_end_matches("/manifest.json")
            .trim_end_matches('/')
            .to_owned()
    };
    base(a) == base(b)
}

/// Starts Connect beside the player: what it says goes to the phones.
pub fn start(app: &App, online: &Online, player: &Arc<Player>) -> Session {
    let window = app.as_weak();
    let shown: Arc<OnceLock<Session>> = Arc::default();
    let devices = Devices::open(online, {
        let (shown, window) = (shown.clone(), window.clone());
        move || {
            if let Some(session) = shown.get() {
                show(&window, session);
            }
        }
    });
    let toasting = window.clone();
    let session = Session::new(devices.clone(), player.clone(), move |text| {
        let _ = toasting
            .upgrade_in_event_loop(move |app| app.global::<Toast>().invoke_say(text.into()));
    });
    let _ = shown.set(session.clone());
    let heard = session.clone();
    let (online, liking) = (online.clone(), window.clone());
    let relaying = session.clone();
    let _ = ciel_core::addons::RELAY.set(Box::new(move |url| phone::relay(&relaying, url)));
    devices.run(move |from, message| {
        phone::heard(&heard, from, &message);
        match &message {
            // The phone's star: the same song here follows it.
            Message::Favorite { id, liked } => {
                let (id, liked) = (id.clone(), *liked);
                let _ = liking.upgrade_in_event_loop(move |app| {
                    let music = app.global::<Music>();
                    if music.get_now().item.id == id.as_str() {
                        music.set_liked(liked);
                    }
                });
            }
            Message::AddonsRequest => {
                let addons = online.addons().into_iter().map(|addon| ConnectAddon {
                    url: addon.base_url,
                    name: addon.label,
                    kind: "addon".into(),
                    relay_enabled: false,
                });
                let addons = addons.collect();
                heard.devices.send(
                    from,
                    Message::Addons {
                        addons,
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
            show(&window, &heard);
        }
    });
    session.run();
    session
}

pub fn join(app: &App, screen: &Screen) {
    let page = app.global::<Page>();
    show(&app.as_weak(), &screen.connect);
    let (session, window) = (screen.connect.clone(), app.as_weak());
    page.on_rename(move |name| {
        session.devices.rename(&name);
        show(&window, &session);
    });
    let (session, window) = (screen.connect.clone(), app.as_weak());
    page.on_set_form(move |form| {
        session.devices.set_form(&form);
        show(&window, &session);
    });
    let (on, window) = (screen.clone(), app.as_weak());
    page.on_add_addon(move |url| {
        super::addons::add(&on, &url);
        show(&window, &on.connect);
    });
    let session = screen.connect.clone();
    page.on_toggled(move |on| session.devices.set_enabled(on));
    let session = screen.connect.clone();
    page.on_pair(move |id| session.devices.pair(&id));
    let session = screen.connect.clone();
    page.on_cancel_pairing(move || session.devices.cancel_pairing());
    let session = screen.connect.clone();
    page.on_forget(move |id| session.devices.forget(&id));
    let (session, window) = (screen.connect.clone(), app.as_weak());
    page.on_play_on(move |id| {
        session.play_on(&id);
        show(&window, &session);
    });
    let (session, window) = (screen.connect.clone(), app.as_weak());
    page.on_take_back(move || {
        session.take_back();
        show(&window, &session);
    });
    let session = screen.connect.clone();
    page.on_control(move |action| {
        let playing = app_playing(&session);
        let action = match action.as_str() {
            "play-pause" if playing => "pause",
            "play-pause" => "play",
            other => other,
        };
        session.control(Control::new(action));
    });
}

fn app_playing(session: &Session) -> bool {
    let remote = session.remote();
    session
        .devices
        .list()
        .into_iter()
        .find(|d| Some(&d.id) == remote.as_ref())
        .and_then(|d| d.state)
        .is_some_and(|s| s.playing)
}

/// A star tapped here repaints the phone's at once.
pub fn tell_liked(session: &Session, id: &str, liked: bool) {
    if !is_portable(id) {
        return;
    }
    for peer in session.devices.connected() {
        session.devices.send(
            &peer,
            Message::Favorite {
                id: id.to_owned(),
                liked,
            },
        );
    }
}
