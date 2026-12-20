//! The welcome's artist picker: the charts' artists, or a search, and the picks kept as
//! `seedArtists` ({name, browseId}, as the phone keeps them) for Home's picks to start from.

use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicU64, Ordering::Relaxed},
};

use ciel_core::model::Item;
use serde_json::json;
use slint::ComponentHandle;

use super::{Screen, list};
use crate::{App, ArtistChoice, Look, Starter};

pub const KEY: &str = "seedArtists";
const MOST: usize = 12;

#[derive(Default)]
struct Choices {
    picked: Vec<Item>,
    found: Vec<Item>,
}

pub(super) fn join(app: &App, screen: &Screen) {
    if app.global::<Look>().get_welcomed() {
        return;
    }
    let choices = Arc::new(Mutex::new(Choices::default()));
    // Only the newest search is shown.
    let asked = Arc::new(AtomicU64::new(0));
    let find = {
        let (screen, choices, asked) = (screen.clone(), choices.clone(), asked.clone());
        move |text: slint::SharedString| {
            let turn = asked.fetch_add(1, Relaxed) + 1;
            let typed = text.trim().to_owned();
            let (choices, asked) = (choices.clone(), asked.clone());
            screen.window.unwrap().global::<Starter>().set_busy(true);
            screen.ask(
                move |youtube| match typed.chars().count() {
                    0 | 1 => youtube.top_artists(),
                    _ => youtube.search_artists(&typed),
                },
                move |app, found| {
                    if asked.load(Relaxed) != turn {
                        return;
                    }
                    let found = found.unwrap_or_else(|problem| {
                        eprintln!("artists: {problem:#}");
                        Vec::new()
                    });
                    lock(&choices).found = found;
                    show(app, &lock(&choices));
                },
            );
        }
    };
    find("".into());
    let view = app.global::<Starter>();
    view.on_search(find);
    let (window, kept) = (screen.window.clone(), choices.clone());
    view.on_toggle(move |id| {
        let mut choices = lock(&kept);
        if let Some(at) = choices
            .picked
            .iter()
            .position(|item| item.id == id.as_str())
        {
            choices.picked.remove(at);
        } else if choices.picked.len() < MOST {
            let found = choices
                .found
                .iter()
                .find(|item| item.id == id.as_str())
                .cloned();
            choices.picked.extend(found);
        }
        show(&window.unwrap(), &choices);
    });
    let online = screen.online.clone();
    view.on_keep(move || {
        let picked = &lock(&choices).picked;
        let kept: Vec<_> = picked
            .iter()
            .map(|item| json!({ "name": item.title, "browseId": item.id }))
            .collect();
        online.store().settings.set(KEY, json!(kept));
    });
}

fn lock(choices: &Mutex<Choices>) -> std::sync::MutexGuard<'_, Choices> {
    choices.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The picked ones first, so they can be taken back after another search.
fn show(app: &App, choices: &Choices) {
    let choice = |item: &Item, picked| ArtistChoice {
        id: item.id.as_str().into(),
        name: item.title.as_str().into(),
        art: item.thumbnail.as_deref().unwrap_or_default().into(),
        picked,
    };
    let rest = choices
        .found
        .iter()
        .filter(|item| !choices.picked.iter().any(|picked| picked.id == item.id));
    let shown = choices
        .picked
        .iter()
        .map(|item| choice(item, true))
        .chain(rest.map(|item| choice(item, false)));
    let view = app.global::<Starter>();
    view.set_shown(list(shown));
    view.set_picked(choices.picked.len() as i32);
    view.set_busy(false);
}
