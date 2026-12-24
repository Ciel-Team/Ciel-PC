//! Which genres someone listens to, from MusicBrainz's tags on their artists, as the
//! Android app finds them.

use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex, PoisonError},
    thread,
    time::Duration,
};

use serde_json::Value;
use ureq::Agent;

use crate::studio::lexicon::GENRES;

/// Shown while nothing is known.
const STARTERS: [&str; 3] = ["Pop", "Hip hop", "Rock"];
/// How many of the most played artists are asked about.
const ARTISTS: usize = 8;
/// MusicBrainz asks for no more than one request a second.
const SPACING: Duration = Duration::from_millis(1500);
const AGENT_NAME: &str = concat!(
    "Ciel/",
    env!("CARGO_PKG_VERSION"),
    " ( https://ciel.party )"
);

static AGENT: LazyLock<Agent> = LazyLock::new(|| {
    let agent = Agent::config_builder().user_agent(AGENT_NAME);
    let patience = Some(Duration::from_secs(10));
    agent.timeout_global(patience).build().into()
});

/// Held while asking, so two callers still keep the spacing.
static KNOWN: LazyLock<Mutex<HashMap<String, Vec<String>>>> = LazyLock::new(Mutex::default);

fn clean(tag: &str) -> String {
    let tag = tag.to_lowercase().replace('-', " ").replace('&', "and");
    let kept: String = tag
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == ' ')
        .collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The genre a tag stands for, spelled for a title.
fn genre(tag: &str) -> Option<String> {
    let cleaned = match clean(tag).as_str() {
        "rnb" | "r and b" | "rhythm and blues" => "randb".to_owned(),
        "hiphop" => "hip hop".to_owned(),
        "lofi" => "lo fi".to_owned(),
        "kpop" => "k pop".to_owned(),
        other => other.to_owned(),
    };
    GENRES.iter().find(|known| clean(known) == cleaned)?;
    let spelled = match cleaned.as_str() {
        "randb" => "R&B",
        "edm" => "EDM",
        "lo fi" => "Lo-Fi",
        "hip hop" => "Hip-Hop",
        "k pop" => "K-Pop",
        "j pop" => "J-Pop",
        other => {
            let mut letters = other.chars();
            let first = letters.next()?.to_uppercase();
            return Some(first.chain(letters).collect());
        }
    };
    Some(spelled.to_owned())
}

/// The two best voted genres of the artist by that very name.
fn tagged(reply: &Value, name: &str) -> Vec<String> {
    let wanted = name.trim().to_lowercase();
    let is = |named: &Value| named.as_str().is_some_and(|n| n.to_lowercase() == wanted);
    let found = reply["artists"].as_array().into_iter().flatten().find(|a| {
        let mut aliases = a["aliases"].as_array().into_iter().flatten();
        is(&a["name"]) || is(&a["sort-name"]) || aliases.any(|alias| is(&alias["name"]))
    });
    let mut tags: Vec<&Value> = found
        .and_then(|a| a["tags"].as_array())
        .into_iter()
        .flatten()
        .collect();
    tags.sort_by_key(|tag| std::cmp::Reverse(tag["count"].as_i64().unwrap_or(0)));
    let mut genres: Vec<String> = Vec::new();
    for name in tags.iter().filter_map(|tag| genre(tag["name"].as_str()?)) {
        if genres.len() < 2 && !genres.contains(&name) {
            genres.push(name);
        }
    }
    genres
}

fn of(name: &str) -> Vec<String> {
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(genres) = known.get(name) {
        return genres.clone();
    }
    let query = format!(
        "artist:\"{}\"",
        name.replace('\\', "\\\\").replace('"', "\\\"")
    );
    let reply = AGENT
        .get("https://musicbrainz.org/ws/2/artist/")
        .query("query", &query)
        .query("fmt", "json")
        .query("limit", "5")
        .call()
        .and_then(|mut reply| reply.body_mut().read_json::<Value>());
    thread::sleep(SPACING);
    // A failed request is asked again next time.
    let Ok(reply) = reply else { return Vec::new() };
    let genres = tagged(&reply, name);
    known.insert(name.to_owned(), genres.clone());
    genres
}

/// The three genres heard most, from `(artist, milliseconds)` pairs, most heard first.
pub fn top(artists: &[(String, u64)]) -> Vec<String> {
    let found = known(artists);
    if found.is_empty() {
        return STARTERS.map(str::to_owned).to_vec();
    }
    found
}

/// The same, empty when nothing is known.
pub fn known(artists: &[(String, u64)]) -> Vec<String> {
    let mut heard: Vec<(String, u64)> = Vec::new();
    for (artist, ms) in artists.iter().take(ARTISTS) {
        for genre in of(artist) {
            match heard.iter_mut().find(|(known, _)| *known == genre) {
                Some((_, total)) => *total += ms,
                None => heard.push((genre, *ms)),
            }
        }
    }
    heard.sort_by_key(|(_, ms)| std::cmp::Reverse(*ms));
    heard.into_iter().take(3).map(|(genre, _)| genre).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_the_named_artists_known_genres_count() {
        let reply = json!({ "artists": [
            { "name": "Other", "tags": [{ "name": "jazz", "count": 9 }] },
            { "name": "SZA", "tags": [
                { "name": "american", "count": 9 },
                { "name": "r&b", "count": 5 },
                { "name": "pop", "count": 2 },
                { "name": "soul", "count": 1 },
            ] },
        ] });
        assert_eq!(tagged(&reply, "sza"), ["R&B", "Pop"]);
    }
}
