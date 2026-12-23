//! The providers that time words, or have Apple's own files.

use std::{
    collections::{BTreeSet, HashMap},
    sync::{Arc, LazyLock, mpsc::channel},
    thread,
};

use regex::Regex;
use serde::Deserialize;
use serde_json::Value;

use super::{
    envelope, lrc,
    model::{Line, Run, sides, with_gaps, words},
    sources::Query,
    ttml,
    web::{Web, address},
};
use crate::youtube::plain;

impl Query {
    /// Whole seconds, or nothing when nobody knows.
    pub(super) fn length(&self) -> String {
        match self.seconds as i64 {
            0 => String::new(),
            seconds => seconds.to_string(),
        }
    }

    fn album(&self) -> &str {
        self.album.as_deref().unwrap_or_default()
    }
}

// lrc.red: Apple's files, by the recording's number.

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Hit {
    pub isrc: String,
    title: String,
    artist: String,
    duration: Option<f64>,
    #[serde(rename = "lyricsUrl")]
    file: Option<String>,
}

fn file_of(isrc: &str) -> Option<String> {
    static ISRC: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[A-Z]{2}[A-Z0-9]{3}\d{7}$").expect("it is fixed"));
    let isrc = isrc.trim().to_uppercase();
    ISRC.is_match(&isrc)
        .then(|| format!("https://lrc.red/s/{isrc}.ttml"))
}

/// Words that make a title another version, so both must have them or neither.
const VERSIONS: [&str; 21] = [
    "live",
    "remix",
    "remixed",
    "mix",
    "acoustic",
    "unplugged",
    "instrumental",
    "karaoke",
    "cappella",
    "acapella",
    "demo",
    "edit",
    "version",
    "cover",
    "sped",
    "slowed",
    "reverb",
    "nightcore",
    "lofi",
    "orchestral",
    "extended",
];

fn bare(text: &str) -> String {
    let letters = |c: char| if c.is_alphanumeric() { c } else { ' ' };
    plain(&plain(text).chars().map(letters).collect::<String>())
}

/// The name itself, and the words that say which version it is.
fn core(title: &str) -> (String, BTreeSet<String>) {
    static BRACKETS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[(\[][^)\]]*[)\]]").expect("it is fixed"));
    let notes = BRACKETS.find_iter(title).map(|found| found.as_str());
    let mut notes: Vec<&str> = notes.collect();
    let name = BRACKETS.replace_all(title, " ");
    let name = match name.split_once(" - ") {
        Some((name, _)) => bare(name),
        None => bare(&name),
    };
    notes.extend(title.split_once(" - ").map(|(_, note)| note));
    let notes = bare(&notes.join(" "));
    let versions = notes.split(' ').filter(|word| VERSIONS.contains(word));
    let versions = versions.map(str::to_owned).collect();
    match name.is_empty() {
        true => (bare(title), versions),
        false => (name, versions),
    }
}

fn artists(names: &str) -> BTreeSet<String> {
    static BETWEEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\s*(?:,|&|;|/|\s+and\s+|\s+x\s+|\s+with\s+|\s+feat\.?\s+|\s+ft\.?\s+)\s*")
            .expect("it is fixed")
    });
    let names = BETWEEN.split(names).map(bare);
    names.filter(|name| !name.is_empty()).collect()
}

/// The hit that is this very recording, the closest in length first.
fn best(hits: Vec<Hit>, query: &Query) -> Option<Hit> {
    let (name, by) = (core(&query.title), artists(&query.artist));
    let distance = |hit: &Hit| match hit.duration {
        Some(length) if query.seconds > 0.0 => (length - query.seconds).abs(),
        _ => 0.0,
    };
    let mut hits: Vec<Hit> = hits
        .into_iter()
        .filter(|hit| {
            file_of(&hit.isrc).is_some()
                && core(&hit.title) == name
                && (by.is_empty() || !artists(&hit.artist).is_disjoint(&by))
                && distance(hit) <= 3.0
        })
        .collect();
    hits.sort_by(|a, b| distance(a).total_cmp(&distance(b)));
    hits.into_iter().next()
}

pub fn lrc_red(web: &Web, query: &Query) -> Option<Vec<Line>> {
    #[derive(Deserialize)]
    struct Found {
        hits: Vec<Hit>,
    }
    let read = |url: &str| Some(ttml::read(&web.file(url)?)).filter(|lines| !lines.is_empty());
    let known = query.isrc.as_deref().and_then(file_of);
    if let Some(lines) = known.as_deref().and_then(read) {
        return Some(lines);
    }
    let words = format!("{} {}", query.title, query.artist);
    let found: Found = web.json("https://lrc.red/search.json", &[("q", words.trim())])?;
    let url = file_of(&best(found.hits, query)?.isrc)?;
    (known.as_ref() != Some(&url)).then(|| read(&url))?
}

// BiniLyrics identifies the recording and links to the same files.

pub fn identify(web: &Web, query: &Query) -> Option<Hit> {
    #[derive(Deserialize)]
    struct Found {
        results: Vec<Hit>,
    }
    let url = "https://lyrics-api.binimum.org/";
    let found: Found = match &query.isrc {
        Some(isrc) => web.json(url, &[("isrc", isrc)]),
        None => web.json(
            url,
            &[
                ("track", &query.title),
                ("artist", &query.artist),
                ("album", query.album()),
                ("duration", &query.length()),
            ],
        ),
    }?;
    found.results.into_iter().next()
}

pub fn bini(web: &Web, query: &Query, known: Option<Hit>) -> Option<Vec<Line>> {
    let hit = known.or_else(|| identify(web, query))?;
    Some(ttml::read(&web.file(&hit.file?)?))
}

// BetterLyrics: Apple's timings, or QQ Music's when the id starts with `qq/`.

pub fn better_lyrics(web: &Web, query: &Query, from: &str) -> Option<Vec<Line>> {
    let asked = [
        ("s", query.title.as_str()),
        ("a", &query.artist),
        ("d", &query.length()),
        ("al", query.album()),
    ];
    let url = format!("https://lyrics-api.boidu.dev/{from}getLyrics");
    Some(envelope::open(&web.text(&address(&url, &asked)?)?))
}

// Unison: written by listeners.

pub fn unison(web: &Web, query: &Query) -> Option<Vec<Line>> {
    let asked = [
        ("song", query.title.as_str()),
        ("artist", &query.artist),
        ("album", query.album()),
        ("duration", &query.length()),
    ];
    read_unison(&web.json("https://unison.boidu.dev/lyrics", &asked)?)
}

fn read_unison(reply: &Value) -> Option<Vec<Line>> {
    let data = &reply["data"];
    let text = data["lyrics"]
        .as_str()
        .filter(|_| reply["success"] == true)?;
    let is = |key: &str, value| {
        let found = data[key].as_str();
        found.is_some_and(|found| found.eq_ignore_ascii_case(value))
    };
    Some(match () {
        () if is("format", "ttml") => ttml::read(text),
        () if is("syncType", "plain") => lrc::read_plain(text),
        () => lrc::read(text),
    })
}

// LyricsPlus: two copies of one service.

const MIRRORS: [&str; 2] = [
    "https://lyricsplus.prjktla.my.id",
    "https://lyricsplus.binimum.org",
];

#[derive(Default, Deserialize)]
#[serde(default)]
struct Plus {
    lyrics: Vec<PlusLine>,
    metadata: PlusAbout,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct PlusAbout {
    agents: HashMap<String, PlusSinger>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct PlusSinger {
    r#type: Option<String>,
    alias: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct PlusLine {
    time: Option<f64>,
    duration: f64,
    text: String,
    syllabus: Vec<PlusLine>,
    element: Value,
}

fn read_plus(reply: Plus) -> Vec<Line> {
    let mut sung: Vec<(Line, Value)> = Vec::new();
    for row in reply.lyrics {
        let Some(from) = row.time.map(|time| time as i64) else {
            continue;
        };
        let runs = row.syllabus.into_iter().filter_map(|part| {
            let from = part.time? as i64;
            Some(Run {
                from,
                to: from + part.duration as i64,
                raw: part.text,
            })
        });
        let words = words(&runs.collect::<Vec<_>>(), true);
        let until = (row.duration > 0.0).then_some(from + row.duration as i64);
        let line = match words.is_empty() {
            true => Line {
                until,
                ..Line::plain(from, row.text.trim())
            },
            false => Line::sung(from, words),
        };
        if !line.is_gap() {
            sung.push((line, row.element));
        }
    }
    sung.sort_by_key(|(line, _)| line.from);
    let agents = reply.metadata.agents.into_iter();
    let types: HashMap<String, String> = agents
        .filter_map(|(id, singer)| Some((singer.alias.unwrap_or(id), singer.r#type?)))
        .collect();
    let singers: Vec<Option<String>> = sung
        .iter()
        .map(|(_, element)| element["singer"].as_str().map(str::to_owned))
        .collect();
    let placed = sung.into_iter().zip(sides(&singers, &types));
    let lines = placed.map(|((line, element), right)| {
        let mut tags = element.as_array().into_iter().flatten();
        let opposite = tags.any(|tag| tag == "opposite" || tag == "right");
        Line {
            right: right || opposite,
            ..line
        }
    });
    with_gaps(lines.collect())
}

/// Asks both; the first with something to show wins.
pub fn lyrics_plus(web: &Arc<Web>, query: &Query) -> Option<Vec<Line>> {
    let (send, receive) = channel();
    for mirror in MIRRORS {
        let (web, query, send) = (web.clone(), query.clone(), send.clone());
        thread::spawn(move || {
            let asked = [
                ("title", query.title.as_str()),
                ("artist", &query.artist),
                ("duration", &query.length()),
                ("album", query.album()),
                ("isrc", query.isrc.as_deref().unwrap_or_default()),
            ];
            let reply = web.json(&format!("{mirror}/v2/lyrics/get"), &asked);
            let _ = send.send(reply.map(read_plus));
        });
    }
    drop(send);
    let mut answers = receive.into_iter().flatten();
    answers.find(|lines| !lines.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(name: &str) -> String {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/lyrics/");
        std::fs::read_to_string(format!("{folder}{name}")).unwrap()
    }

    fn let_down() -> Query {
        Query {
            title: "Let Down".into(),
            artist: "Radiohead".into(),
            seconds: 299.0,
            ..Query::default()
        }
    }

    #[track_caller]
    fn by_words(lines: &[Line]) {
        let timed = lines.iter().filter(|line| !line.words.is_empty()).count();
        assert!(timed > 20, "only {timed} lines have words");
        let text: String = lines.iter().map(|line| line.text.to_lowercase()).collect();
        assert!(text.contains("hysterical and useless"), "{text}");
        assert!(lines.is_sorted_by_key(|line| line.from));
    }

    #[test]
    fn reads_each_word_timed_sample() {
        by_words(&ttml::read(&sample("lrc-red-document.ttml")));
        by_words(&envelope::open(&sample("betterlyrics.json")));
        by_words(&envelope::open(&sample("betterlyrics-portato.json")));
        let unison = serde_json::from_str(&sample("unison.json")).unwrap();
        by_words(&read_unison(&unison).unwrap());
        let plus = sample("lyricsplus-lyricsplus.prjktla.my.id.json");
        by_words(&read_plus(serde_json::from_str(&plus).unwrap()));
    }

    #[test]
    fn picks_the_recording_itself() {
        let found: Value = serde_json::from_str(&sample("lrc-red-search.json")).unwrap();
        let hits: Vec<Hit> = serde_json::from_value(found["hits"].clone()).unwrap();
        assert_eq!(
            best(hits.clone(), &let_down()).unwrap().isrc,
            "GBBKS1700111"
        );
        let live = Query {
            title: "Let Down (Live)".into(),
            ..let_down()
        };
        assert!(best(hits, &live).is_none());
        let bini: Value = serde_json::from_str(&sample("binilyrics.json")).unwrap();
        let first: Hit = serde_json::from_value(bini["results"][0].clone()).unwrap();
        assert_eq!(first.file, file_of(&first.isrc));
    }
}

#[cfg(test)]
mod stress;
