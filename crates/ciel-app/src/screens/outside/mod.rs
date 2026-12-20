//! Ciel outside its own window: the tray and its menu, the taskbar player, the buttons under
//! the taskbar's small picture, the media keys and the mini player.
//! shortcut: Windows only, as Ciel itself is so far; macOS and Linux need their own.

#[macro_use]
mod macros;
mod art;
mod mini;
mod strip;
mod tray;

use std::{
    cell::{Cell, OnceCell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

use ciel_core::store::Store;
use ciel_platform::shell::{
    Press,
    media::{Card, MediaKeys},
    screen,
    taskbar::Buttons,
    tray::Tray,
};
use serde_json::{Value, json};
use slint::{
    CloseRequestResponse, ComponentHandle, Timer, TimerMode,
    winit_030::{
        WinitWindowAccessor,
        winit::{
            raw_window_handle::{HasWindowHandle, RawWindowHandle},
            window::Window as WinitWindow,
        },
    },
};

use super::Screen;
use crate::{
    Account, App, Look, MiniPlayer, Music, Outside, Pictures, TaskbarPlayer, TrayMenu,
    player::local::is_youtube,
};

/// 2.x keeps its desktop settings under this key of `ciel-desktop.json`.
const SETTINGS: &str = "settings";
const KEEPS: &str = "closeToTray";
const TASKBAR: &str = "taskbarPlaybackControls";
/// These two are beside it.
const BRAND: &str = "brandIcon";
const HINTED: &str = "trayHintShown";
/// How often the taskbar is looked at.
const LOOK: Duration = Duration::from_secs(2);

struct Hub {
    screen: Screen,
    tray: RefCell<Option<Tray>>,
    buttons: RefCell<Option<Buttons>>,
    media: RefCell<Option<MediaKeys>>,
    menu: RefCell<Option<TrayMenu>>,
    /// When the menu last went, since pressing the tray again takes it away first.
    menu_went: Cell<Option<Instant>>,
    /// The playlists the tray's menu shows.
    playlists: RefCell<Vec<String>>,
    strip: RefCell<Option<TaskbarPlayer>>,
    mini: RefCell<Option<MiniPlayer>>,
    /// Where the mini player was last.
    mini_place: Cell<Option<(i32, i32)>>,
    /// The main window went because the mini player came.
    mini_hid: Cell<bool>,
    timer: Timer,
}

thread_local! {
    static HUB: OnceCell<Rc<Hub>> = const { OnceCell::new() };
}

fn hub() -> Option<Rc<Hub>> {
    HUB.with(|hub| hub.get().cloned())
}

pub(super) fn join(app: &App, screen: &Screen) {
    let store = screen.online.store();
    let brand = store.desktop.get(BRAND).and_then(Value::as_str);
    let brand = art::brand(brand.unwrap_or_default());
    let (keeps, taskbar) = (setting(&store, KEEPS), setting(&store, TASKBAR));
    drop(store);

    let outside = app.global::<Outside>();
    outside.set_here(true);
    outside.set_brand(brand.into());
    outside.set_keeps(keeps);
    outside.set_taskbar(taskbar);
    outside.set_light_taskbar(screen::is_light());

    let hub = Rc::new(Hub {
        screen: screen.clone(),
        tray: RefCell::default(),
        buttons: RefCell::default(),
        media: RefCell::default(),
        menu: RefCell::default(),
        menu_went: Cell::default(),
        playlists: RefCell::default(),
        strip: RefCell::default(),
        mini: RefCell::default(),
        mini_place: Cell::default(),
        mini_hid: Cell::default(),
        timer: Timer::default(),
    });
    let _ = HUB.with(|place| place.set(hub.clone()));

    /// Gives a button the hub and the main window.
    macro_rules! on {
        ($button:ident, |$on:ident, $app:ident $(, $value:ident)*| $does:expr) => {
            {
                let $on = hub.clone();
                outside.$button(move |$($value),*| {
                    let $app = $on.screen.window.unwrap();
                    $does;
                });
            }
        };
    }
    on!(on_open, |_hub, app| open(&app));
    on!(on_hide, |_hub, app| hide(&app));
    on!(on_quit, |_hub, _app| {
        let _ = slint::quit_event_loop();
    });
    on!(on_open_mini, |hub, app| hub.open_mini(&app));
    on!(on_set_keeps, |hub, app, keeps| {
        app.global::<Outside>().set_keeps(keeps);
        hub.save(KEEPS, keeps);
        hub.show_tray(&app);
    });
    on!(on_set_taskbar, |hub, app, taskbar| {
        app.global::<Outside>().set_taskbar(taskbar);
        hub.save(TASKBAR, taskbar);
        hub.place_strip(&app);
    });
    on!(on_set_brand, |hub, app, brand| {
        let brand = art::brand(&brand);
        app.global::<Outside>().set_brand(brand.into());
        let mut store = hub.screen.online.store();
        store.desktop.set(BRAND, json!(brand));
        drop(store);
        if let Some(tray) = &mut *hub.tray.borrow_mut() {
            tray.set_picture(&art::tray(brand));
        }
    });

    let app = app.as_weak();
    // The window itself is only there once the app runs.
    let begun = slint::spawn_local(async move {
        let main = app.unwrap();
        if let Ok(window) = main.window().winit_window().await {
            hub.begin(&main, &window);
        }
    });
    if let Err(problem) = begun {
        eprintln!("outside: {problem}");
    }
}

impl Hub {
    fn begin(self: &Rc<Self>, app: &App, window: &WinitWindow) {
        self.show_tray(app);
        if let Some(window) = handle(window) {
            match Buttons::new(window, art::faces(app), press) {
                Ok(buttons) => {
                    buttons.set_pictures(&art::buttons(screen::is_light()));
                    self.buttons.replace(Some(buttons));
                }
                Err(problem) => eprintln!("taskbar buttons: {problem:#}"),
            }
            match MediaKeys::new(window, press) {
                Ok(media) => {
                    self.media.replace(Some(media));
                }
                Err(problem) => eprintln!("media keys: {problem:#}"),
            }
        }
        self.place_strip(app);
        follow(app);
        let hub = self.clone();
        self.timer.start(TimerMode::Repeated, LOOK, move || {
            hub.place_strip(&hub.screen.window.unwrap());
        });
    }

    /// The tray is there while closing the window keeps the music on.
    fn show_tray(&self, app: &App) {
        let outside = app.global::<Outside>();
        if !outside.get_keeps() {
            self.tray.take();
        } else if self.tray.borrow().is_none() {
            match Tray::new(&art::tray(&outside.get_brand()), press) {
                Ok(tray) => {
                    self.tray.replace(Some(tray));
                    follow(app);
                }
                Err(problem) => eprintln!("tray: {problem:#}"),
            }
        }
    }

    fn save(&self, key: &str, on: bool) {
        let mut store = self.screen.online.store();
        let saved = store.desktop.get(SETTINGS).cloned();
        let mut saved = saved.unwrap_or(json!({}));
        if let Some(saved) = saved.as_object_mut() {
            saved.insert(key.into(), json!(on));
        }
        store.desktop.set(SETTINGS, saved);
    }
}

/// On unless it was turned off.
fn setting(store: &Store, key: &str) -> bool {
    let saved = store.desktop.get(SETTINGS);
    saved.and_then(|saved| saved.get(key)) != Some(&Value::Bool(false))
}

/// Windows says this in the middle of other work, or on a thread of its own, so it waits
/// for its turn.
fn press(press: Press) {
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(hub) = hub() {
            hub.pressed(press);
        }
    });
}

impl Hub {
    fn pressed(&self, press: Press) {
        let app = self.screen.window.unwrap();
        let music = app.global::<Music>();
        let playing = music.get_now().playing;
        match press {
            Press::Open => open(&app),
            Press::Menu => self.open_menu(&app),
            Press::Shuffle => music.invoke_shuffle(),
            Press::Previous => music.invoke_back(),
            Press::PlayPause => music.invoke_play_pause(),
            Press::Play if !playing => music.invoke_play_pause(),
            Press::Pause if playing => music.invoke_play_pause(),
            Press::Play | Press::Pause => {}
            Press::Next => music.invoke_next(),
            Press::Repeat => music.invoke_repeat(),
            Press::Seek(to) => music.invoke_seek(to as f32),
            Press::TrayLost => {
                if let Some(tray) = &*self.tray.borrow() {
                    tray.add();
                }
            }
        }
    }
}

/// Brings everything out here up to date with the main window.
pub fn follow(app: &App) {
    let Some(hub) = hub() else { return };
    let music = app.global::<Music>();
    let outside = app.global::<Outside>();
    let now = music.get_now();
    let some = !now.item.id.is_empty();
    let more = slint::Model::row_count(&music.get_queue()) > 0;
    let youtube = some && is_youtube(&now.item.id);
    outside.set_has_next(more || (some && (now.repeat != "off" || now.autoplay)));
    outside.set_can_rate(youtube && app.global::<Account>().get_signed_in());
    outside.set_can_radio(youtube);

    if let Some(tray) = &mut *hub.tray.borrow_mut() {
        tray.set_tip(&tip(&now.item.title, &now.item.detail));
    }
    if let Some(buttons) = &*hub.buttons.borrow() {
        buttons.set(art::faces(app));
    }
    if let Some(media) = &mut *hub.media.borrow_mut() {
        let shown = media.show(&Card {
            title: now.item.title.into(),
            artist: now.item.detail.into(),
            album: now.item.album.into(),
            art: now.item.art.into(),
            playing: now.playing,
            has_next: outside.get_has_next(),
            position: now.position,
            duration: now.duration,
        });
        if let Err(problem) = shown {
            eprintln!("media keys: {problem:#}");
        }
    }
    if let Some(menu) = &*hub.menu.borrow() {
        copy!(app, menu);
    }
    if let Some(strip) = &*hub.strip.borrow() {
        copy!(app, strip);
    }
    if let Some(mini) = &*hub.mini.borrow() {
        copy!(app, mini);
    }
}

/// What the tray says under the pointer; Windows has little room for it.
fn tip(title: &str, artist: &str) -> String {
    let song: Vec<&str> = [title, artist]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect();
    if song.is_empty() {
        return "Ciel".into();
    }
    let song = song.join(" — ");
    let short: String = song.chars().take(96).collect();
    let more = if short.len() < song.len() { "…" } else { "" };
    format!("{short}{more} • Ciel")
}

/// Brings the main window back, in place of the mini player.
pub fn open(app: &App) {
    if let Some(hub) = hub() {
        hub.mini_hid.set(false);
        hub.close_mini(app);
        hub.hide_menu();
    }
    show(app, true);
    app.window()
        .with_winit_window(|window: &WinitWindow| window.focus_window());
}

fn hide(app: &App) {
    if let Some(hub) = hub() {
        hub.hide_menu();
    }
    show(app, false);
}

/// The window is kept, only out of sight, as the media keys and taskbar buttons are its.
fn show(app: &App, on: bool) {
    app.window().with_winit_window(|window: &WinitWindow| {
        window.set_visible(on);
        if on {
            window.set_minimized(false);
        }
    });
    app.global::<Outside>().set_hidden(!on);
    follow(app);
}

/// Closing the window keeps the music on while the tray is there to bring it back.
pub fn closing(app: &App) -> CloseRequestResponse {
    let Some(hub) = hub() else {
        let _ = slint::quit_event_loop();
        return CloseRequestResponse::HideWindow;
    };
    if hub.tray.borrow().is_none() {
        let _ = slint::quit_event_loop();
        return CloseRequestResponse::HideWindow;
    }
    hide(app);
    let mut store = hub.screen.online.store();
    if store.desktop.get(HINTED) != Some(&Value::Bool(true)) {
        store.desktop.set(HINTED, json!(true));
        if let Some(tray) = &*hub.tray.borrow() {
            tray.say(
                "Ciel is still running",
                "Music keeps playing. Click the tray icon to bring Ciel back, or right-click it to quit.",
            );
        }
    }
    CloseRequestResponse::KeepWindowShown
}

pub fn open_mini(app: &App) {
    if let Some(hub) = hub() {
        hub.open_mini(app);
    }
}

/// Windows' own name for a window.
fn handle(window: &WinitWindow) -> Option<isize> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
        _ => None,
    }
}

fn handle_of(window: &slint::Window) -> Option<isize> {
    window.with_winit_window(handle).flatten()
}

/// Lets go of a window that may be in the middle of telling Ciel to close it.
fn drop_later<T: 'static>(window: T) {
    Timer::single_shot(Duration::ZERO, move || drop(window));
}

#[cfg(test)]
mod tests;
