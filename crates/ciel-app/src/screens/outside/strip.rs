//! The small player on the taskbar itself.

use anyhow::Result;
use ciel_platform::shell::screen::{self, Screen as Monitor};
use slint::{
    ComponentHandle, PhysicalPosition,
    winit_030::{WinitWindowAccessor, winit::window::Window as WinitWindow},
};

use super::{Hub, art, follow, handle_of, hub};
use crate::{App, Music, Outside, Pictures, TaskbarPlayer};

const MARGIN: f32 = 4.0;
const TALLEST: f32 = 36.0;
/// Room for the clock and the tray.
const CLOCK: f32 = 220.0;
const BARS: std::ops::RangeInclusive<f32> = 20.0..=120.0;

impl Hub {
    /// Looks at the taskbar again and puts the player there, if it fits.
    pub(super) fn place_strip(&self, app: &App) {
        let outside = app.global::<Outside>();
        let light = screen::is_light();
        if light != outside.get_light_taskbar() {
            outside.set_light_taskbar(light);
            if let Some(buttons) = &*self.buttons.borrow() {
                buttons.set_pictures(&art::buttons(light));
            }
            follow(app);
        }
        if !outside.get_taskbar() {
            if let Some(strip) = self.strip.take() {
                let _ = strip.hide();
                super::drop_later(strip);
            }
            return;
        }
        if self.strip.borrow().is_none() {
            match self.make_strip() {
                Ok(strip) => {
                    self.strip.replace(Some(strip));
                    follow(app);
                }
                Err(problem) => {
                    eprintln!("taskbar player: {problem:#}");
                    return;
                }
            }
        }
        let strip = self.strip.borrow();
        let Some(strip) = &*strip else { return };
        let place = match screen::is_covered() {
            true => None,
            false => spot(
                &screen::screen(None),
                strip.get_wide(),
                screen::is_centred(),
            ),
        };
        let window = strip.window();
        window.with_winit_window(|window: &WinitWindow| window.set_visible(place.is_some()));
        if let Some((x, y, high)) = place {
            strip.set_high(high);
            window.set_position(PhysicalPosition::new(x, y));
            if let Some(window) = handle_of(window) {
                screen::keep_out_of_the_way(window);
                screen::lift(window);
            }
        }
    }

    fn make_strip(&self) -> Result<TaskbarPlayer> {
        let strip = TaskbarPlayer::new()?;
        connect!(self, strip);
        strip.global::<Outside>().on_taskbar_menu(|| {
            // Waits for an answer, which the press itself must not.
            let _ = slint::invoke_from_event_loop(|| {
                if let Some(hub) = hub() {
                    hub.ask_strip();
                }
            });
        });
        // The first look at the taskbar puts it in its place.
        strip
            .window()
            .set_position(PhysicalPosition::new(-9999, -9999));
        strip.show()?;
        Ok(strip)
    }

    fn ask_strip(&self) {
        let owner = self.strip.borrow().as_ref().map(|s| handle_of(s.window()));
        let Some(Some(owner)) = owner else { return };
        let app = self.screen.window.unwrap();
        match screen::ask(owner, &["Open Ciel", "Hide taskbar player"]) {
            Some(0) => super::open(&app),
            Some(1) => app.global::<Outside>().invoke_set_taskbar(false),
            _ => {}
        }
    }
}

/// Where it goes and how high it may be; nowhere without a usual taskbar at the bottom.
fn spot(on: &Monitor, wide: f32, centred: bool) -> Option<(i32, i32, f32)> {
    let real = |length: f32| (length * on.scale).round() as i32;
    let bar = (on.all.bottom() - on.free.bottom()) as f32 / on.scale;
    if !BARS.contains(&bar) {
        return None;
    }
    let high = TALLEST.min(bar - MARGIN);
    // The pictures in the middle leave the left side free.
    let x = match centred {
        true => on.all.x + real(MARGIN),
        false => on.all.right() - real(wide + CLOCK + MARGIN),
    };
    let y = on.free.bottom() + real((bar - high) / 2.0);
    Some((x, y, high))
}

#[cfg(test)]
mod tests {
    use ciel_platform::shell::screen::Area;

    use super::*;

    #[test]
    fn sits_in_a_bottom_taskbar_and_nowhere_else() {
        let area = |y, height| Area {
            x: 0,
            y,
            width: 1920,
            height,
        };
        let on = |free| Monitor {
            all: area(0, 1080),
            free,
            scale: 1.0,
        };
        let usual = on(area(0, 1032));
        assert_eq!(spot(&usual, 278.0, true), Some((4, 1038, 36.0)));
        assert_eq!(spot(&usual, 278.0, false), Some((1418, 1038, 36.0)));
        let thin = on(area(0, 1050));
        assert_eq!(spot(&thin, 278.0, true), Some((4, 1052, 26.0)));
        // At the top, hidden, or at the side.
        for free in [area(48, 1032), area(0, 1080)] {
            assert_eq!(spot(&on(free), 278.0, true), None);
        }
    }
}
