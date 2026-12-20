//! The providers without word timings: KuGou, LRCLIB and Genius.

use std::sync::LazyLock;

use base64::{Engine, prelude::BASE64_STANDARD};
use regex::Regex;
use serde::Deserialize;
use serde_json::Value;

use super::{
    lrc::{read, unescape},
    model::Line,
    sources::Query,
    web::Web,
};

fn squeeze(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The cleaned text, or the text itself when cleaning leaves nothing.
fn or_itself(clean: &str, text: &str) -> String {
    let clean = squeeze(clean);
    if clean.is_empty() {
        squeeze(text)
    } else {
        clean
    }
}

// KuGou.

#[derive(Deserialize)]
struct Song {
    hash: String,
    #[serde(default)]
    duration: f64,
}

/// Its files open and close with credits stamped like lyrics, such as "作词: …".
fn without_credits(text: &str) -> String {
    static STAMPED: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\[\d{2}:\d{2}\.\d{2,3}\]").expect("it is fixed"));
    static CREDIT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r".+\][^\[]+[:：].+").expect("it is fixed"));
    const DEEP: usize = 31;
    let rows: Vec<&str> = text.lines().filter(|row| STAMPED.is_match(row)).collect();
    let head = rows.iter().take(DEEP).rposition(|row| CREDIT.is_match(row));
    let rows = &rows[head.map_or(0, |at| at + 1)..];
    let foot = rows.len().saturating_sub(DEEP);
    let tail = rows[foot..].iter().rposition(|row| CREDIT.is_match(row));
    rows[..tail.map_or(rows.len(), |at| foot + at)].join("\n")
}

pub fn kugou(web: &Web, query: &Query) -> Option<Vec<Line>> {
    static BRACKETS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[(（].*?[)）]").expect("it is fixed"));
    let bare = |text: &str| or_itself(&BRACKETS.replace_all(text, ""), text);
    let album = query.album.as_deref().unwrap_or_default();
    let words = format!("{} - {} {album}", bare(&query.title), bare(&query.artist));
    let reply: Option<Value> = web.json(
        "https://mobileservice.kugou.com/api/v3/search/song",
        &[
            ("version", "9108"),
            ("plat", "0"),
            ("pagesize", "8"),
            ("showtype", "0"),
            ("keyword", words.trim()),
        ],
    );
    let found = reply.map(|mut reply| reply["data"]["info"].take());
    let songs: Option<Vec<Song>> = found.and_then(|all| serde_json::from_value(all).ok());
    let mut songs = songs.unwrap_or_default();
    let distance = |song: &Song| (song.duration - query.seconds).abs();
    songs.retain(|song| query.seconds <= 0.0 || distance(song) <= 8.0);
    songs.sort_by(|a, b| distance(a).total_cmp(&distance(b)));

    let search = |by: &[(&str, &str)]| {
        let mut asked = vec![("ver", "1"), ("man", "yes"), ("client", "pc")];
        asked.extend(by);
        let reply: Value = web.json("https://lyrics.kugou.com/search", &asked)?;
        let first = &reply["candidates"][0];
        let part = |key: &str| first[key].as_str().map(str::to_owned);
        Some((part("id")?, part("accesskey")?))
    };
    let mut songs = songs.iter();
    let (id, key) = songs
        .find_map(|song| search(&[("hash", &song.hash)]))
        .or_else(|| {
            let length = match query.length().as_str() {
                "" => String::new(),
                seconds => format!("{seconds}000"),
            };
            search(&[("keyword", words.trim()), ("duration", &length)])
        })?;
    read_kugou(&web.json(
        "https://lyrics.kugou.com/download",
        &[
            ("fmt", "lrc"),
            ("charset", "utf8"),
            ("client", "pc"),
            ("ver", "1"),
            ("id", &id),
            ("accesskey", &key),
        ],
    )?)
}

fn read_kugou(reply: &Value) -> Option<Vec<Line>> {
    let file = BASE64_STANDARD.decode(reply["content"].as_str()?).ok()?;
    Some(read(&without_credits(&String::from_utf8_lossy(&file))))
}

// LRCLIB.

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    synced_lyrics: Option<String>,
    duration: Option<f64>,
}

/// The entry with times closest in length.
fn closest(entries: Vec<Entry>, seconds: f64) -> Option<String> {
    let timed = entries.into_iter().filter_map(|entry| {
        let text = entry.synced_lyrics?;
        (!text.trim().is_empty())
            .then_some(((entry.duration.unwrap_or_default() - seconds).abs(), text))
    });
    let closest = timed.min_by(|a, b| a.0.total_cmp(&b.0));
    closest.map(|(_, text)| text)
}

pub fn lrclib(web: &Web, query: &Query) -> Option<Vec<Line>> {
    static NOISE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\((?:from|feat\.?|official|lyrical|video|audio|remix)[^)]*\)|\[[^\]]*\]|\b(?:official (?:video|audio|music video)|lyrical|full song|4k video)\b")
            .expect("it is fixed")
    });
    let clean = |text: &str| {
        let clean = NOISE.replace_all(text, " ");
        or_itself(clean.split(" | ").next().unwrap_or_default(), text)
    };
    let (title, artist) = (clean(&query.title), clean(&query.artist));
    let mut asked = vec![("track_name", title.as_str()), ("artist_name", &artist)];
    let search = web.json("https://lrclib.net/api/search", &asked);
    let length = query.length();
    asked.push(("duration", &length));
    let exact: Option<Entry> = web.json("https://lrclib.net/api/get", &asked);
    let text = closest(exact.into_iter().collect(), query.seconds)
        .or_else(|| closest(search?, query.seconds))?;
    Some(read(&text))
}

// Genius: no times at all.

/// The words on its page, with "[Chorus]" and the blank lines between verses.
fn read_page(page: &str) -> Vec<Line> {
    static TAG: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?s)<!--.*?-->|<(/?)([a-zA-Z0-9]+)([^>]*)>").expect("it is fixed")
    });
    /// Parts of the page inside the lyrics that aren't lyrics.
    const OTHERS: [&str; 4] = [
        r#"data-exclude-from-selection="true""#,
        "LyricsHeader__Container",
        "SongBioPreview",
        "InreadAd",
    ];
    const ALONE: [&str; 4] = ["br", "img", "input", "hr"];
    let (mut text, mut at) = (String::new(), 0);
    // How many tags are open since the lyrics began, and where a skipped part started.
    let (mut depth, mut skipped) = (0, None);
    for found in TAG.captures_iter(page) {
        let Some(tag) = found.get(0) else { continue };
        if depth > 0 && skipped.is_none() {
            text.push_str(&page[at..tag.start()]);
        }
        at = tag.end();
        let Some(name) = found.get(2).map(|name| name.as_str().to_lowercase()) else {
            continue;
        };
        let about = &found[3];
        if ALONE.contains(&name.as_str()) || about.ends_with('/') {
            if name == "br" && depth > 0 && skipped.is_none() {
                text.push('\n');
            }
        } else if !found[1].is_empty() {
            if skipped == Some(depth) {
                skipped = None;
            }
            if depth == 1 {
                text.push('\n');
            }
            depth = (depth - 1).max(0);
        } else if depth > 0 || about.contains(r#"data-lyrics-container="true""#) {
            depth += 1;
            let other = matches!(name.as_str(), "button" | "script" | "style")
                || OTHERS.iter().any(|other| about.contains(other));
            if other && skipped.is_none() {
                skipped = Some(depth);
            }
        }
    }
    let mut lines: Vec<Line> = Vec::new();
    for row in text.lines() {
        let row = squeeze(&unescape(row).replace('\u{feff}', " "));
        if !row.is_empty() || lines.last().is_some_and(|line| !line.is_gap()) {
            lines.push(Line::plain(0, row));
        }
    }
    while lines.last().is_some_and(Line::is_gap) {
        lines.pop();
    }
    lines
}

/// The address of the search's best match.
fn best_page(reply: &Value, title: &str, artist: &str) -> Option<String> {
    let sections = reply["response"]["sections"].as_array()?;
    let songs = sections.iter().find(|section| section["type"] == "song")?;
    let score = |song: &Value| {
        let part = |key: &str| song[key].as_str().unwrap_or_default().to_lowercase();
        let close = |a: &str, b: &str| !b.is_empty() && (a.contains(b) || b.contains(a));
        let (name, by, path) = (part("title"), part("artist_names"), part("path"));
        let mut score = match () {
            () if name == title => 50,
            () if close(&name, title) => 25,
            () => 0,
        };
        score += match () {
            () if by == artist => 40,
            () if close(&by, artist) => 20,
            () => 0,
        };
        if path.contains("translation") && !title.contains("translation") {
            score -= 30;
        }
        if path.contains("tracklist") || path.contains("album-art") {
            score -= 50;
        }
        score
    };
    let hits = songs["hits"].as_array()?.iter().map(|hit| &hit["result"]);
    let scored = hits.map(|song| (score(song), song));
    // The first of equals, as the search ranked them.
    let (_, song) = scored
        .filter(|(score, _)| *score > 0)
        .reduce(|best, next| if next.0 > best.0 { next } else { best })?;
    song["url"].as_str().map(str::to_owned)
}

pub fn genius(web: &Web, query: &Query) -> Option<Vec<Line>> {
    static BRACKETS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[(\[].*?[)\]]").expect("it is fixed"));
    let (title, artist) = (&query.title, &query.artist);
    let letters = |c: char| if c.is_alphanumeric() { c } else { ' ' };
    let bare = BRACKETS.replace_all(title, " ");
    let bare = or_itself(&bare.chars().map(letters).collect::<String>(), title);
    let mut asked = Vec::new();
    for words in [
        format!("{artist} {title}"),
        format!("{artist} {bare}"),
        bare.clone(),
    ] {
        if asked.contains(&words) {
            continue;
        }
        let url = "https://genius.com/api/search/multi";
        let page = web
            .json(url, &[("q", words.trim())])
            .and_then(|reply: Value| {
                best_page(&reply, &bare.to_lowercase(), &artist.to_lowercase())
            })
            .filter(|page| page.starts_with("https://genius.com/"));
        let lines = page.and_then(|page| Some(read_page(&web.text(&page)?)));
        if let Some(lines) = lines.filter(|lines| !lines.is_empty()) {
            return Some(lines);
        }
        asked.push(words);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(name: &str) -> Value {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/lyrics/");
        serde_json::from_str(&std::fs::read_to_string(format!("{folder}{name}")).unwrap()).unwrap()
    }

    #[test]
    fn reads_kugou_without_its_credits() {
        let lines = read_kugou(&sample("kugou-download.json")).unwrap();
        assert!(lines.len() > 20);
        let sung = vec!["[00:09.00]One"; 70].join("\n");
        let file = format!("[00:01.00]作词：Someone\n{sung}\n[00:15.00]OP: Label");
        assert_eq!(without_credits(&file), sung);
    }

    #[test]
    fn reads_lrclib() {
        let exact: Entry = serde_json::from_value(sample("lrclib-get.json")).unwrap();
        assert!(read(&closest(vec![exact], 299.0).unwrap()).len() > 20);
        let all: Vec<Entry> = serde_json::from_value(sample("lrclib-search.json")).unwrap();
        assert!(read(&closest(all, 299.0).unwrap()).len() > 20);
    }

    #[test]
    fn finds_and_reads_a_genius_page() {
        let found = best_page(&sample("genius-search.json"), "let down", "radiohead").unwrap();
        assert_eq!(found, "https://genius.com/Radiohead-let-down-lyrics");
        let page = r#"<div><div data-lyrics-container="true" class="x"><div data-exclude-from-selection="true"><div>12 Contributors</div></div>[Verse]<br/>One &amp; <a href="/1"><span>two</span></a><br><br/>Three</div><p>Not this</p></div>"#;
        let lines = read_page(page);
        let texts: Vec<_> = lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(texts, ["[Verse]", "One & two", "", "Three"]);
    }
}

#[cfg(test)]
mod stress {
    use super::*;
    use crate::stress::{damage, survives};

    fn sample(name: &str) -> Value {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/lyrics/");
        serde_json::from_str(&std::fs::read_to_string(format!("{folder}{name}")).unwrap()).unwrap()
    }

    #[test]
    fn line_readers_survive_damage() {
        survives("kugou", &sample("kugou-download.json"), 2000, damage, |v| {
            drop(read_kugou(v))
        });
        survives("lrclib", &sample("lrclib-search.json"), 2000, damage, |v| {
            if let Ok(all) = serde_json::from_value::<Vec<Entry>>(v.clone()) {
                drop(closest(all, 299.0).map(|entry| read(&entry)));
            }
        });
    }
}
