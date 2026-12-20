//! Content Preference › Feed countries: Home and new releases as chosen countries see them.

use std::sync::{Arc, Mutex, PoisonError};

use ciel_core::choices;
use serde_json::json;
use slint::{ComponentHandle, ModelRc, VecModel};

use super::Screen;
use crate::{App, Country, Preferences};

const KEY: &str = "feedCountries";
/// Every country YouTube knows, as Ciel Desktop lists them, by name.
const ALL: &str = include_str!("../../assets/countries.txt");

fn all() -> impl Iterator<Item = (&'static str, &'static str)> {
    ALL.lines().filter_map(|line| line.split_once(' '))
}

pub(super) fn join(app: &App, screen: &Screen) {
    let saved: Vec<String> = screen
        .online
        .store()
        .settings
        .get(KEY)
        .cloned()
        .map(serde_json::from_value)
        .and_then(Result::ok)
        .unwrap_or_default();
    let known: Vec<String> = saved
        .into_iter()
        .filter(|c| all().any(|(code, _)| code == c))
        .collect();
    choices::set_feed_countries(known);
    let search = Arc::new(Mutex::new(String::new()));
    show(app, "");
    let view = app.global::<Preferences>();
    let (window, searching) = (app.as_weak(), search.clone());
    view.on_search_countries(move |text| {
        *searching.lock().unwrap_or_else(PoisonError::into_inner) = text.to_string();
        show(&window.unwrap(), &text);
    });
    let (on, searching) = (screen.clone(), search.clone());
    view.on_toggle_country(move |code| {
        let mut chosen = choices::feed_countries();
        match chosen.iter().position(|c| c == code.as_str()) {
            Some(at) => drop(chosen.remove(at)),
            None => chosen.push(code.to_string()),
        }
        keep(&on, chosen);
        show(
            &on.window.unwrap(),
            &searching.lock().unwrap_or_else(PoisonError::into_inner),
        );
    });
    let on = screen.clone();
    view.on_reset_countries(move || {
        keep(&on, Vec::new());
        *search.lock().unwrap_or_else(PoisonError::into_inner) = String::new();
        show(&on.window.unwrap(), "");
    });
}

fn keep(screen: &Screen, chosen: Vec<String>) {
    screen.online.keep(KEY, json!(chosen));
    choices::set_feed_countries(chosen);
}

fn show(app: &App, search: &str) {
    let chosen = choices::feed_countries();
    let wanted = search.trim().to_lowercase();
    let countries = all()
        .filter(|(code, name)| format!("{name} {code}").to_lowercase().contains(&wanted))
        .map(|(code, name)| Country {
            code: code.into(),
            name: name.into(),
            picked: chosen.iter().any(|c| c == code),
        });
    let name = |code: &String| {
        all()
            .find(|(c, _)| c == code)
            .map_or(code.clone(), |(_, n)| n.to_owned())
    };
    let view = app.global::<Preferences>();
    view.set_countries(ModelRc::new(VecModel::from(countries.collect::<Vec<_>>())));
    view.set_any_country(!chosen.is_empty());
    view.set_feed_countries(match chosen.is_empty() {
        true => "Automatic · where YouTube sees this computer".into(),
        false => chosen
            .iter()
            .map(name)
            .collect::<Vec<_>>()
            .join(", ")
            .into(),
    });
}
