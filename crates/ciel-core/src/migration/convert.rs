//! Version 2's browser settings, renamed and reshaped into the keys `settings.json` uses.

use std::collections::HashMap;

use serde_json::{Map, Value, json};

use crate::ai_music;

type Found = Vec<(&'static str, Value)>;

/// Version 2's browser storage: every value is text, some of it JSON.
struct Old<'a>(&'a HashMap<String, String>);

impl Old<'_> {
    fn text(&self, key: &str) -> Option<&str> {
        self.0.get(key).map(String::as_str)
    }

    fn json(&self, key: &str) -> Option<Value> {
        serde_json::from_str(self.text(key)?).ok()
    }

    fn object(&self, key: &str) -> Option<Value> {
        self.json(key).filter(Value::is_object)
    }
}

/// Version 2's browser settings, as 3.0 keeps them in `settings.json`.
pub fn settings(local: &HashMap<String, String>) -> Vec<(&'static str, Value)> {
    let old = Old(local);
    let mut out = Found::new();
    look(&old, &mut out);
    player(&old, &mut out);
    unchanged(&old, &mut out);
    switches(&old, &mut out);
    ai_music_choices(&old, &mut out);
    own_library(&old, &mut out);
    party(&old, &mut out);
    out
}

/// Theme, colours and the other appearance choices, gathered under `look`.
fn look(old: &Old, out: &mut Found) {
    const WORDS: [(&str, &str); 6] = [
        ("theme", "ciel:theme"),
        ("palette", "app.ciel.haze:palette:v1"),
        ("accent", "app.ciel.haze:accent:v1"),
        ("accentStyle", "app.ciel.haze:accent-style:v1"),
        ("accentMulti", "app.ciel.haze:accent-multi:v1"),
        ("fullScreenTheme", "ciel:fs-theme"),
    ];
    // The new name, the old one, and whether the old value means on.
    type On = fn(&str) -> bool;
    const SWITCHES: [(&str, &str, On); 5] = [
        // On unless it says "off".
        ("liveBackground", "app.ciel.haze:live-background:v1", |v| {
            v != "off"
        }),
        ("sidebarCollapsed", "ciel:sidebar-collapsed", |v| v == "1"),
        ("welcomed", "app.ciel.haze:welcome-complete:v1", |v| {
            v == "yes"
        }),
        ("reduceMotion", "app.ciel.haze:reduce-motion:v1", |v| {
            v == "on"
        }),
        // 3.0 asks the opposite question.
        ("liquidGlass", "app.ciel.haze:reduce-blur:v1", |v| v != "on"),
    ];
    let mut look = Map::new();
    for (ours, theirs) in WORDS {
        if let Some(value) = old.text(theirs) {
            look.insert(ours.into(), json!(value));
        }
    }
    for (ours, theirs, on) in SWITCHES {
        if let Some(value) = old.text(theirs) {
            look.insert(ours.into(), json!(on(value)));
        }
    }
    if !look.is_empty() {
        out.push(("look", Value::Object(look)));
    }
}

/// The player's own settings, and the switches version 2 stored alongside them.
fn player(old: &Old, out: &mut Found) {
    let mut player = old.object("ciel:player").unwrap_or_else(|| json!({}));
    // 3.0 keeps these three on their own.
    for key in ["showNerdStats", "preferMusicOnly", "syncSong"] {
        if let Some(on) = player[key].as_bool() {
            out.push((key, json!(on)));
        }
    }
    let level = old.text("ciel:karaoke-level");
    if let Some(level) = level.and_then(|level| level.parse::<f64>().ok()) {
        player["karaokeLevel"] = json!(level);
    }
    if let Some(sleep) = old.json("ciel:sleep-timer") {
        if let Some(fade) = sleep["fadeOut"].as_bool() {
            player["sleepFadeOut"] = json!(fade);
        }
        if let Some(minutes) = sleep["customMinutes"].as_u64() {
            player["sleepMinutes"] = json!(minutes);
        }
    }
    if player.as_object().is_some_and(|player| !player.is_empty()) {
        out.push(("player", player));
    }
}

/// Choices whose shape is the same in both versions.
fn unchanged(old: &Old, out: &mut Found) {
    for (ours, theirs) in [
        ("lyrics", "ciel:lyrics"),
        ("radioStations", "app.ciel.haze:radio-stations:v1"),
        ("audioLab", "app.ciel.haze:audio-lab:v1"),
        ("downloads", "ciel:downloads"),
        ("feedCountries", "app.ciel.haze:feed-countries:v1"),
    ] {
        if let Some(value) = old.json(theirs) {
            out.push((ours, value));
        }
    }
    // These were kept as `{state, version}`: only the state is wanted.
    for (ours, theirs) in [
        ("apple", "ciel:apple"),
        ("discord", "ciel:discord"),
        ("signature", "ciel:signature"),
        ("spotify", "ciel:spotify"),
    ] {
        let state = old.json(theirs).map(|kept| kept["state"].clone());
        if let Some(state) = state.filter(Value::is_object) {
            out.push((ours, state));
        }
    }
    // The add-on page's choices were never wrapped in a `state`.
    if let Some(choices) = old.object("ciel:addons") {
        out.push(("addonChoices", choices));
    }
    if let Some(ids) = old.json("ciel:original-version").filter(Value::is_array) {
        out.push(("originalVersion", ids));
    }
    // Plain words, not JSON.
    for (ours, theirs) in [
        ("ciel:automix-memory-warning", "ciel:automix-memory-warning"),
        ("presenceId", "ciel:presence-id"),
        ("partyDeviceId", "ciel:deviceId"),
    ] {
        if let Some(value) = old.text(theirs) {
            out.push((ours, json!(value)));
        }
    }
}

/// On or off choices kept at the top level.
fn switches(old: &Old, out: &mut Found) {
    for (ours, theirs, on) in [
        ("hideTopPicks", "app.ciel.haze:hide-top-picks:v1", "on"),
        ("hideMoods", "app.ciel.haze:hide-moods:v1", "on"),
        ("premiumAudio", "ciel:youtube-premium-audio", "1"),
    ] {
        if let Some(value) = old.text(theirs) {
            out.push((ours, json!(value == on)));
        }
    }
    let history = old.json("ciel:history");
    if let Some(on) = history.and_then(|kept| kept.pointer("/state/share")?.as_bool()) {
        out.push(("shareHistory", json!(on)));
    }
}

/// "Hide all AI music" is its own switch now; the rest of that record stays together.
fn ai_music_choices(old: &Old, out: &mut Found) {
    let Some(mut kept) = old.object("app.ciel.haze:ai-music:v1") else {
        return;
    };
    let hide_all = kept.as_object_mut().and_then(|kept| kept.remove("hideAll"));
    if let Some(on) = hide_all.and_then(|on| on.as_bool()) {
        out.push(("hideAiMusic", json!(on)));
    }
    out.push((ai_music::KEY, kept));
}

/// The library kept on this computer, and the artists picked on the welcome screen.
fn own_library(old: &Old, out: &mut Found) {
    let Some(mut own) = old.object("app.ciel.haze:own-library:v1") else {
        return;
    };
    // The picked artists move out, under the names the phone uses.
    let picks = own.as_object_mut().and_then(|own| own.remove("picks"));
    let picks: Vec<Value> = picks
        .iter()
        .filter_map(Value::as_array)
        .flatten()
        .filter(|pick| pick["id"].is_string())
        .map(|pick| json!({ "name": pick["name"], "browseId": pick["id"] }))
        .collect();
    if !picks.is_empty() {
        out.push(("seedArtists", json!(picks)));
    }
    out.push(("ownLibrary", own));
}

/// Listen Together's nickname and server.
fn party(old: &Old, out: &mut Found) {
    let Some(party) = old.json("ciel:party") else {
        return;
    };
    for (ours, theirs) in [
        ("partyNickname", "nickname"),
        ("partyServer", "customServer"),
    ] {
        if let Some(value) = party[theirs].as_str().filter(|value| !value.is_empty()) {
            out.push((ours, json!(value)));
        }
    }
}
