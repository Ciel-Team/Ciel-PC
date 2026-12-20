//! How the songs the searches find become the playlist: the phone's `PlaylistRanker`
//! and `Sequencer`.

use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

use regex::Regex;

use super::{Brief, Curve, MAX_COUNT, Vocals, lexicon::energy_of_all};
use crate::{
    matching::{fold, normalize},
    model::Track,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QueryKind {
    Songs,
    Playlists,
    ArtistRadio,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Query {
    pub text: String,
    pub kind: QueryKind,
    pub energy: Option<f32>,
    pub weight: f32,
}

/// What Ciel knows of the person's listening.
#[derive(Clone, Debug, Default)]
pub struct Taste {
    /// 0 to 1, by artist key.
    pub artists: HashMap<String, f32>,
    pub known: HashSet<String>,
}

#[derive(Clone, Debug)]
pub struct Hit {
    pub query: usize,
    pub rank: usize,
}

#[derive(Clone, Debug)]
pub struct Candidate {
    pub track: Track,
    pub hits: Vec<Hit>,
}

#[derive(Clone, Debug)]
pub struct Draft {
    pub track: Track,
    pub score: f32,
    pub energy: f32,
    pub reasons: Vec<String>,
    pub locked: bool,
}

static BRACKETS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\((?:feat|ft|with|prod)[^)]*\)|\[(?:feat|ft)[^\]]*\]|\(?(?:\d{4} )?remaster(?:ed)?(?: \d{4})?\)?|- (?:\d{4} )?remaster(?:ed)?.*$").unwrap()
});
static VARIANT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(live|remix|rmx|sped up|slowed|reverb|nightcore|8d|karaoke|cover|acoustic version|bootleg|mashup|club version|club mix|extended mix|dub mix)\b|[-(\[][^-(\[]*\bmix\b[^)\]]*[)\]]?\s*$").unwrap()
});
static COMPILATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\s\|\s|\b\d+\s*(?:hours?|hrs?)\b|\b(?:full album|compilation|playlist|nonstop|non-stop|megamix|dj set|live set)\b|\bmix\s*(?:\||-|\d)").unwrap()
});
const MIN_SECONDS: f64 = 70.0;
const MAX_SECONDS: f64 = 15.0 * 60.0;
const AVERAGE_SECONDS: f64 = 216.0;

fn word_only(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// One song however it is titled: "Song (feat. X)" and "Song - 2011 Remaster" are one.
pub fn identity(track: &Track) -> String {
    let title = BRACKETS
        .replace_all(&fold(&normalize(&track.title)), "")
        .into_owned();
    format!("{}|{}", word_only(&title), artist_key(track))
}

pub fn artist_key(track: &Track) -> String {
    artist_key_of(track.artists.first().map_or("", |a| a.name.as_str()))
}

/// An artist's name as Studio compares it.
pub fn artist_key_of(artist: &str) -> String {
    word_only(&fold(&normalize(artist)))
}

pub fn allowed(brief: &Brief, track: &Track) -> bool {
    let artist = normalize(&track.artist_line());
    let title = normalize(&track.title);
    if brief
        .avoid_artists
        .iter()
        .any(|a| artist.contains(&normalize(a)))
    {
        return false;
    }
    if (brief.clean && track.explicit) || (!brief.allow_variants && VARIANT.is_match(&title)) {
        return false;
    }
    if COMPILATION.is_match(&track.title.to_lowercase()) {
        return false;
    }
    if brief.vocals == Vocals::Vocal && title.contains("instrumental") {
        return false;
    }
    let album = track
        .album
        .as_ref()
        .map(|a| normalize(&a.name))
        .unwrap_or_default();
    let words = format!(" {title} {album} ");
    if brief
        .avoid
        .iter()
        .any(|a| words.contains(&format!(" {} ", a.to_lowercase())))
    {
        return false;
    }
    track
        .duration_sec
        .is_none_or(|s| (MIN_SECONDS..=MAX_SECONDS).contains(&s))
}

fn score(
    brief: &Brief,
    queries: &[Query],
    c: &Candidate,
    taste: &Taste,
    semantic: Option<f32>,
) -> Draft {
    let mut reasons = Vec::new();
    let best = c
        .hits
        .iter()
        .min_by_key(|h| h.rank)
        .expect("a candidate was found by a search");
    let query = &queries[best.query];
    let mut relevance = c
        .hits
        .iter()
        .map(|h| queries[h.query].weight / (1.0 + h.rank as f32 * 0.15))
        .sum::<f32>()
        .min(2.0);
    let distinct = c
        .hits
        .iter()
        .map(|h| &queries[h.query].text)
        .collect::<HashSet<_>>()
        .len();
    if distinct > 1 {
        relevance += 0.15 * (distinct - 1) as f32;
        reasons.push(format!("Turned up in {distinct} searches"));
    }
    reasons.push(match query.kind {
        QueryKind::ArtistRadio => format!("Related to {}", query.text),
        QueryKind::Playlists => format!("From playlists for “{}”", query.text),
        QueryKind::Songs => format!("Matches “{}”", query.text),
    });
    let affinity = taste
        .artists
        .get(&artist_key(&c.track))
        .copied()
        .unwrap_or(0.0);
    let known = taste.known.contains(&c.track.video_id);
    let (d, k) = (brief.discovery, f32::from(u8::from(known)));
    let familiarity =
        (1.0 - d) * (0.35 * k + 0.25 * affinity) + d * (0.3 * (1.0 - k) + 0.15 * (1.0 - affinity));
    if known && d < 0.5 {
        reasons.push("One you play".to_owned());
    }
    if !known && d >= 0.5 {
        reasons.push("New to you".to_owned());
    }
    if affinity > 0.5 {
        reasons.push("An artist you play often".to_owned());
    }
    let top = c
        .hits
        .iter()
        .filter(|h| queries[h.query].kind == QueryKind::Songs && h.rank < 3)
        .count();
    let mainstream = (0.5 - brief.underground) * 0.6 * top as f32 / c.hits.len() as f32;
    let meaning = semantic.map_or(0.0, |s| 0.6 * s);
    if meaning > 0.35 {
        reasons.push("Close to what you described".to_owned());
    }
    let energies: Vec<f32> = c
        .hits
        .iter()
        .filter_map(|h| queries[h.query].energy)
        .collect();
    let energy = match energies.is_empty() {
        false => energies.iter().sum::<f32>() / energies.len() as f32,
        true => energy_of_all(&brief.moods).unwrap_or(0.5),
    };
    reasons.truncate(3);
    let score = relevance + familiarity + mainstream + meaning;
    Draft {
        track: c.track.clone(),
        score,
        energy,
        reasons,
        locked: false,
    }
}

/// The playlist from what was found: best first, but not the same artist over and over.
pub fn select(
    brief: &Brief,
    queries: &[Query],
    pool: &[Candidate],
    taste: &Taste,
    semantic: &[f32],
    locked: &[Draft],
    excluded: &HashSet<String>,
) -> Vec<Draft> {
    let locked_ids: HashSet<String> = locked.iter().map(|d| identity(&d.track)).collect();
    let meaning = |c: &Candidate| {
        c.hits
            .iter()
            .filter_map(|h| semantic.get(h.query).copied())
            .reduce(f32::max)
    };
    let mut remaining: Vec<Draft> = pool
        .iter()
        .filter(|c| {
            !locked_ids.contains(&identity(&c.track))
                && !excluded.contains(&c.track.video_id)
                && allowed(brief, &c.track)
        })
        .map(|c| score(brief, queries, c, taste, meaning(c)))
        .collect();
    remaining.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut picked: Vec<Draft> = locked
        .iter()
        .cloned()
        .map(|d| Draft { locked: true, ..d })
        .collect();
    let mut per_artist: HashMap<String, usize> = HashMap::new();
    for d in &picked {
        *per_artist.entry(artist_key(&d.track)).or_default() += 1;
    }
    let lambda = if brief.max_per_artist <= 1 { 0.6 } else { 0.35 };
    let seconds = |d: &Draft| d.track.duration_sec.unwrap_or(AVERAGE_SECONDS);
    let mut minutes = picked.iter().map(seconds).sum::<f64>() / 60.0;
    let full = |count: usize, minutes: f64| match brief.minutes {
        Some(target) => minutes >= f64::from(target) || count >= MAX_COUNT,
        None => count >= brief.count,
    };
    while !remaining.is_empty() && !full(picked.len(), minutes) {
        let best = remaining
            .iter()
            .enumerate()
            .filter(|(_, d)| {
                per_artist.get(&artist_key(&d.track)).copied().unwrap_or(0) < brief.max_per_artist
            })
            .map(|(i, d)| {
                let alike = picked.iter().map(|p| similarity(p, d)).fold(0.0, f32::max);
                (i, d.score - lambda * alike)
            })
            .max_by(|a, b| a.1.total_cmp(&b.1));
        let Some((at, _)) = best else { break };
        let draft = remaining.remove(at);
        *per_artist.entry(artist_key(&draft.track)).or_default() += 1;
        minutes += seconds(&draft) / 60.0;
        picked.push(draft);
    }
    picked
}

fn similarity(a: &Draft, b: &Draft) -> f32 {
    let album = |d: &Draft| d.track.album.as_ref().and_then(|a| a.id.clone());
    if artist_key(&a.track) == artist_key(&b.track) {
        1.0
    } else if album(a).is_some() && album(a) == album(b) {
        0.7
    } else {
        0.0
    }
}

/// The order it plays in: shaped by the brief's curve, the same artist never twice running.
pub fn order(brief: &Brief, drafts: Vec<Draft>) -> Vec<Draft> {
    if drafts.len() < 3 {
        return drafts;
    }
    let mut keyed: Vec<(f32, Draft)> = drafts
        .into_iter()
        .enumerate()
        .map(|(i, d)| (d.energy + i as f32 * 0.002, d))
        .collect();
    let shaped: Vec<Draft> = match brief.energy {
        Curve::Steady => keyed.into_iter().map(|(_, d)| d).collect(),
        Curve::Build | Curve::Peak | Curve::WindDown => {
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
            let up: Vec<Draft> = keyed.into_iter().map(|(_, d)| d).collect();
            match brief.energy {
                Curve::WindDown => up.into_iter().rev().collect(),
                Curve::Peak => {
                    let (mut rise, mut fall) = (Vec::new(), Vec::new());
                    for (i, d) in up.into_iter().enumerate() {
                        if i % 3 == 2 {
                            fall.push(d)
                        } else {
                            rise.push(d)
                        }
                    }
                    rise.extend(fall.into_iter().rev());
                    rise
                }
                _ => up,
            }
        }
    };
    spread(shaped)
}

fn spread(mut list: Vec<Draft>) -> Vec<Draft> {
    for i in 1..list.len() {
        let before = artist_key(&list[i - 1].track);
        if artist_key(&list[i].track) != before {
            continue;
        }
        if let Some(j) = (i + 1..list.len()).find(|&j| artist_key(&list[j].track) != before) {
            let moved = list.remove(j);
            list.insert(i, moved);
        }
    }
    list
}
