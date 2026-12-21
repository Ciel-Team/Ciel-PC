//! The add-ons somebody added: adding, switching, removing and searching them.

use std::thread;

use anyhow::{Result, bail};
use ciel_core::{addons::Addon, model::Track};
use slint::ComponentHandle;

use super::{Screen, list, tell};
use crate::{AddonRow, App, Find, Toast, online::Online};

pub(super) fn join(app: &App, screen: &Screen) {
    show(app, &screen.online.addons());
    let view = app.global::<Find>();
    let on = screen.clone();
    view.on_turn_addon(move |at| {
        change(&on, |addons| {
            if let Some(addon) = addons.get_mut(at as usize) {
                addon.enabled = !addon.enabled;
            }
        });
    });
    let on = screen.clone();
    view.on_remove_addon(move |at| {
        change(&on, |addons| {
            if (at as usize) < addons.len() {
                addons.remove(at as usize);
            }
        });
    });
    let screen = screen.clone();
    view.on_add_addon(move |typed| add(&screen, typed.trim()));
}

pub(super) fn add(screen: &Screen, typed: &str) {
    let app = screen.window.unwrap();
    let view = app.global::<Find>();
    if typed.is_empty() || view.get_adding() {
        return;
    }
    view.set_addon_problem("".into());
    view.set_adding(true);
    let (typed, on) = (typed.to_owned(), screen.clone());
    screen.away(
        move |online| {
            let addon = online.servers.identify(&typed)?;
            let mut known = online.addons().into_iter();
            if let Some(same) = known.find(|known| known.base_url == addon.base_url) {
                bail!("{} already uses this address", same.name());
            }
            Ok(addon)
        },
        move |app, found| {
            let view = app.global::<Find>();
            view.set_adding(false);
            match found {
                Ok(addon) => {
                    view.set_address("".into());
                    let said = format!("Added {}", addon.name());
                    app.global::<Toast>().invoke_say(said.into());
                    change(&on, |addons| addons.push(addon));
                }
                Err(problem) => view.set_addon_problem(format!("{problem:#}").into()),
            }
        },
    );
}

fn change(screen: &Screen, change: impl FnOnce(&mut Vec<Addon>)) {
    let app = screen.window.unwrap();
    let mut addons = screen.online.addons();
    change(&mut addons);
    tell(&app, screen.online.save_addons(&addons));
    show(&app, &screen.online.addons());
}

fn show(app: &App, addons: &[Addon]) {
    let view = app.global::<Find>();
    view.set_has_addons(addons.iter().any(|addon| addon.enabled));
    view.set_addons(list(addons.iter().map(|addon| AddonRow {
        name: addon.name().into(),
        detail: addon.host().into(),
        on: addon.enabled,
    })));
}

/// Every add-on at once, in their order. One that fails only counts when nobody found anything.
pub(super) fn search(online: &Online, words: &str) -> Result<Vec<Track>> {
    let addons = online.addons();
    let found: Vec<Result<Vec<Track>>> = thread::scope(|scope| {
        let on = addons.iter().filter(|addon| addon.enabled);
        let asked: Vec<_> = on
            .map(|addon| scope.spawn(|| online.servers.search(addon, words)))
            .collect();
        let answers = asked.into_iter().filter_map(|asked| asked.join().ok());
        answers.collect()
    });
    let (found, failed): (Vec<_>, Vec<_>) = found.into_iter().partition(Result::is_ok);
    let songs: Vec<Track> = found.into_iter().flatten().flatten().collect();
    match failed.into_iter().next() {
        Some(problem) if songs.is_empty() => problem,
        _ => Ok(songs),
    }
}
