//! The mini player.

use anyhow::Result;
use ciel_platform::shell::screen::{self, Area};
use slint::{
    CloseRequestResponse, ComponentHandle, PhysicalPosition, winit_030::WinitWindowAccessor,
};

use super::{Hub, drop_later, follow, handle_of, hub, show};
use crate::{App, Lyric, MiniPlayer, Music, Outside, Pictures};

/// From the corner of the screen, the first time.
const MARGIN: f32 = 24.0;

impl Hub {
    pub(super) fn open_mini(&self, app: &App) {
        if self.mini.borrow().is_none() {
            match self.make_mini() {
                Ok(mini) => {
                    self.mini.replace(Some(mini));
                }
                Err(problem) => {
                    eprintln!("mini player: {problem:#}");
                    return;
                }
            }
        }
        self.mini_hid.set(true);
        self.hide_menu();
        show(app, false);
    }

    fn make_mini(&self) -> Result<MiniPlayer> {
        let mini = MiniPlayer::new()?;
        connect!(self, mini);
        lyrics(self, &mini);
        let outside = mini.global::<Outside>();
        // Its own window, so its own icon: the one chosen.
        let main = self.screen.window.unwrap();
        outside.set_brand(main.global::<Outside>().get_brand());
        outside.on_close(close);
        mini.window().on_close_requested(|| {
            close();
            CloseRequestResponse::KeepWindowShown
        });
        outside.on_sized(|open| {
            if let Some(hub) = hub() {
                hub.size_mini(open);
            }
        });

        let on = screen::screen(self.mini_place.get());
        let real = |length: f32| (length * on.scale).round() as i32;
        let whole = |(x, y)| Area {
            x,
            y,
            width: real(mini.get_wide()),
            height: real(mini.get_high()),
        };
        let place = self.mini_place.get().filter(|at| on.free.holds(whole(*at)));
        let (x, y) = place.unwrap_or_else(|| {
            let (free, size) = (on.free, whole((0, 0)));
            (
                (free.right() - size.width - real(MARGIN)).max(free.x),
                (free.bottom() - size.height - real(MARGIN)).max(free.y),
            )
        });
        mini.window().set_position(PhysicalPosition::new(x, y));
        mini.show()?;
        let window = mini.as_weak();
        slint::spawn_local(async move {
            let mini = window.unwrap();
            if mini.window().winit_window().await.is_ok() {
                if let Some(window) = handle_of(mini.window()) {
                    screen::no_button(window);
                }
                if let Some(hub) = hub() {
                    hub.size_mini(false);
                    follow(&hub.screen.window.unwrap());
                }
            }
        })
        .map_err(|problem| anyhow::anyhow!("{problem}"))?;
        Ok(mini)
    }

    /// The window always has room for the panel; without it, that part isn't there.
    fn size_mini(&self, open: bool) {
        let mini = self.mini.borrow();
        let Some(mini) = &*mini else { return };
        let window = mini.window();
        let scale = window.scale_factor();
        let (wide, high) = (mini.get_wide() * scale, mini.get_high() * scale);
        let low = mini.get_low() * scale;
        if let Some(handle) = handle_of(window) {
            let seen = (!open).then_some(Area {
                x: 0,
                y: (high - low).floor() as i32,
                width: wide.ceil() as i32,
                height: low.ceil() as i32 + 1,
            });
            screen::show_only(handle, seen);
        }
        let at = window.position();
        let top = screen::screen(Some((at.x, at.y + high as i32))).free.y;
        if open && at.y < top {
            window.set_position(PhysicalPosition::new(at.x, top));
        }
    }

    pub(super) fn close_mini(&self, app: &App) {
        let Some(mini) = self.mini.take() else { return };
        let at = mini.window().position();
        self.mini_place.set(Some((at.x, at.y)));
        let _ = mini.hide();
        drop_later(mini);
        if self.mini_hid.take() {
            show(app, true);
        }
    }
}

fn close() {
    if let Some(hub) = hub() {
        hub.close_mini(&hub.screen.window.unwrap());
    }
}

/// The lyrics are the main window's, kept in step for as long as they are looked at.
fn lyrics(hub: &Hub, mini: &MiniPlayer) {
    let lyric = mini.global::<Lyric>();
    let main = hub.screen.window.clone();
    lyric.on_load(move || main.unwrap().global::<Lyric>().invoke_load());
    let main = hub.screen.window.clone();
    lyric.on_seek(move |to| main.unwrap().global::<Lyric>().invoke_seek(to));
    let (main, window) = (hub.screen.window.clone(), mini.as_weak());
    lyric.on_step(move || {
        let (Some(app), Some(mini)) = (main.upgrade(), window.upgrade()) else {
            return;
        };
        let (from, to) = (app.global::<Lyric>(), mini.global::<Lyric>());
        from.invoke_step();
        if from.get_edition() != to.get_edition() {
            to.set_edition(from.get_edition());
            to.set_verses(from.get_verses());
            to.set_timed(from.get_timed());
        }
        to.set_focus(from.get_focus());
        to.set_state(from.get_state());
    });
}
