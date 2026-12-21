//! The Ciel icon chosen in Settings: on the tray, the windows (so the taskbar) and the
//! Desktop and Start shortcuts. The program's own icon stays Snow, the usual one.

use ciel_platform::shell::shortcut;
use serde_json::json;
use slint::ComponentHandle;

use super::{BRAND, Hub, art};
use crate::{App, Outside};

impl Hub {
    pub(super) fn set_brand(&self, app: &App, brand: &str) {
        let brand = art::brand(brand);
        app.global::<Outside>().set_brand(brand.into());
        self.screen.online.store().desktop.set(BRAND, json!(brand));
        if let Some(tray) = &mut *self.tray.borrow_mut() {
            tray.set_picture(&art::tray(brand));
        }
        if let Some(mini) = &*self.mini.borrow() {
            mini.global::<Outside>().set_brand(brand.into());
        }
        self.show_on_shortcuts(brand);
    }

    /// An update's installer puts the usual icon back on the shortcuts.
    pub(super) fn keep_on_shortcuts(&self, app: &App) {
        let brand = app.global::<Outside>().get_brand();
        if brand != art::brand("") {
            self.show_on_shortcuts(&brand);
        }
    }

    /// From an .ico of the icon's own name, so Explorer's cache of the last one doesn't stay.
    fn show_on_shortcuts(&self, brand: &str) {
        let folder = self.screen.online.profile().join("icons");
        let icon = folder.join(format!("{brand}.ico"));
        let made =
            std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&icon, art::ico(brand)));
        let shown = made
            .map_err(Into::into)
            .and_then(|()| shortcut::set_icon(&icon));
        if let Err(problem) = shown {
            eprintln!("shortcut icon: {problem:#}");
        }
    }
}
