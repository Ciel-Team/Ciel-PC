//! The menu of the tray's picture.

use std::time::Duration;

use anyhow::Result;
use ciel_platform::shell::screen::{self, Screen as Monitor};
use slint::{
    ComponentHandle, Model, PhysicalPosition,
    winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent},
};

use super::{Hub, handle_of, hub};
use crate::{
    App, MenuRow, Music, Outside, Pictures, TrayMenu,
    screens::{Screen, list},
};

/// Between the menu and the taskbar.
const GAP: f32 = 8.0;
/// A press on the tray this soon after the menu went is what sent it away.
const SAME_PRESS: Duration = Duration::from_millis(300);

impl Hub {
    pub(super) fn open_menu(&self, app: &App) {
        let went = self.menu_went.take();
        if went.is_some_and(|went| went.elapsed() < SAME_PRESS) {
            return;
        }
        if self.menu.borrow().is_none() {
            match self.make_menu() {
                Ok(menu) => {
                    self.menu.replace(Some(menu));
                }
                Err(problem) => {
                    eprintln!("tray menu: {problem:#}");
                    return;
                }
            }
        }
        super::follow(app);
        let at = screen::cursor();
        if let Some(menu) = &*self.menu.borrow() {
            menu.set_playlists(false);
            place(menu, at);
            let menu = menu.as_weak();
            let shown = slint::spawn_local(async move {
                let menu = menu.unwrap();
                if let Ok(window) = menu.window().winit_window().await {
                    window.set_visible(true);
                    drop(window);
                    if let Some(window) = handle_of(menu.window()) {
                        screen::no_button(window);
                    }
                    place(&menu, at);
                    menu.window().with_winit_window(
                        |window: &slint::winit_030::winit::window::Window| window.focus_window(),
                    );
                }
            });
            if let Err(problem) = shown {
                eprintln!("tray menu: {problem}");
            }
        }
    }

    fn make_menu(&self) -> Result<TrayMenu> {
        let menu = TrayMenu::new()?;
        connect!(self, menu);
        let outside = menu.global::<Outside>();
        outside.on_close(|| {
            if let Some(hub) = hub() {
                hub.hide_menu();
            }
        });
        // The menu grew or shrank, and keeps its foot where it was.
        let window = menu.as_weak();
        let (x, _) = screen::cursor();
        outside.on_sized(move |_| {
            if let Some(menu) = window.upgrade() {
                let at = menu.window().position();
                let middle = at.x + menu.window().size().width as i32 / 2;
                place(&menu, (if at.x > 0 { middle } else { x }, i32::MAX));
            }
        });
        let screen = self.screen.clone();
        outside.on_load_playlists(move || load_playlists(&screen));
        let screen = self.screen.clone();
        outside.on_add_to_playlist(move |row| add(&screen, row as usize));
        menu.window().on_winit_window_event(|_, event| {
            if let (WindowEvent::Focused(false), Some(hub)) = (event, hub()) {
                hub.hide_menu();
            }
            EventResult::Propagate
        });
        menu.show()?;
        Ok(menu)
    }

    pub(super) fn hide_menu(&self) {
        if let Some(menu) = &*self.menu.borrow() {
            let shown = menu.window().with_winit_window(
                |window: &slint::winit_030::winit::window::Window| {
                    let shown = window.is_visible() == Some(true);
                    window.set_visible(false);
                    shown
                },
            );
            if shown == Some(true) {
                self.menu_went.set(Some(std::time::Instant::now()));
            }
        }
    }
}

fn place(menu: &TrayMenu, at: (i32, i32)) {
    let on = screen::screen(Some(at));
    let size = (menu.get_wide(), menu.get_high());
    let (x, y) = spot(&on, at, size);
    menu.window().set_position(PhysicalPosition::new(x, y));
}

/// Over the pointer and beside the taskbar, wherever that is, and all of it in sight.
fn spot(on: &Monitor, (x, y): (i32, i32), (width, height): (f32, f32)) -> (i32, i32) {
    let real = |length: f32| (length * on.scale).round() as i32;
    let (width, height, gap) = (real(width), real(height), real(GAP));
    let free = on.free;
    let top = match y {
        y if y >= free.bottom() => free.bottom() - height - gap,
        y if y <= free.y => free.y + gap,
        y => y - height,
    };
    let within = |at: i32, from: i32, to: i32| at.min(to).max(from);
    (
        within(x - width / 2, free.x + gap, free.right() - width - gap),
        within(top, free.y + gap, free.bottom() - height - gap),
    )
}

/// Does something with the menu, if it is still there.
fn with_menu(does: impl FnOnce(&Hub, &Outside<'_>)) {
    if let Some(hub) = hub()
        && let Some(menu) = &*hub.menu.borrow()
    {
        does(&hub, &menu.global::<Outside>());
    }
}

fn load_playlists(screen: &Screen) {
    let id = screen.window.unwrap().global::<Music>().get_now().item.id;
    with_menu(|hub, menu| {
        hub.playlists.take();
        menu.set_playlists(list([]));
        menu.set_playlists_say("Loading playlists…".into());
    });
    screen.ask(
        move |youtube| youtube.own_playlists(&id),
        |_, found| {
            with_menu(|hub, menu| {
                menu.set_playlists_say(
                    match &found {
                        Err(_) => "Couldn’t load playlists",
                        Ok(found) if found.is_empty() => "No playlists yet",
                        Ok(_) => "",
                    }
                    .into(),
                );
                let found = found.unwrap_or_default();
                menu.set_playlists(list(found.iter().map(|playlist| MenuRow {
                    text: playlist.name.as_str().into(),
                    ..MenuRow::default()
                })));
                let ids = found.into_iter().map(|p| p.id.unwrap_or_default());
                hub.playlists.replace(ids.collect());
            });
        },
    );
}

fn add(screen: &Screen, at: usize) {
    let song = screen.window.unwrap().global::<Music>().get_now().item.id;
    let playlist = hub().and_then(|hub| hub.playlists.borrow().get(at).cloned());
    let Some(playlist) = playlist else { return };
    mark(at, &playlist, "Adding…", true);
    let into = playlist.clone();
    screen.ask(
        move |youtube| youtube.add_to_playlist(&into, &[song.into()]),
        move |_, done| match done {
            Ok(()) => mark(at, &playlist, "Added", true),
            Err(_) => mark(at, &playlist, "Failed", false),
        },
    );
}

/// Says how it went on that playlist's row, unless the list is another one by now.
fn mark(at: usize, playlist: &str, said: &str, done: bool) {
    with_menu(|hub, menu| {
        let rows = menu.get_playlists();
        let same = hub
            .playlists
            .borrow()
            .get(at)
            .is_some_and(|id| id == playlist);
        if let (true, Some(mut row)) = (same, rows.row_data(at)) {
            row.trailing = said.into();
            row.disabled = done;
            rows.set_row_data(at, row);
        }
    });
}

#[cfg(test)]
mod tests {
    use ciel_platform::shell::screen::Area;

    use super::*;

    #[test]
    fn the_menu_stays_beside_the_taskbar_and_in_sight() {
        let area = |x, y, width, height| Area {
            x,
            y,
            width,
            height,
        };
        let all = area(0, 0, 1920, 1080);
        let below = Monitor {
            all,
            free: area(0, 0, 1920, 1032),
            scale: 1.0,
        };
        let size = (268.0, 300.0);
        assert_eq!(spot(&below, (1000, 1060), size), (866, 724));
        // Near the clock it would go past the edge.
        assert_eq!(spot(&below, (1900, 1060), size), (1644, 724));
        let above = Monitor {
            free: area(0, 48, 1920, 1032),
            ..below
        };
        assert_eq!(spot(&above, (1000, 20), size), (866, 56));
        let double = Monitor {
            scale: 2.0,
            ..below
        };
        assert_eq!(spot(&double, (1000, 1060), size), (732, 416));
    }
}
