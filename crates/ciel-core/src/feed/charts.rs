//! Apple's most played charts, each entry found on YouTube Music so it plays like
//! anything else. Apple publishes no worldwide chart, so several countries' are merged.

use std::{collections::HashMap, sync::LazyLock, thread, time::Duration};

use anyhow::Result;
use serde_json::Value;
use ureq::Agent;

use crate::{
    matching::{Title, shares_artist},
    model::Item,
    youtube::{USER_AGENT, YouTube},
};

const COUNTRIES: [&str; 10] = ["us", "gb", "ca", "au", "de", "fr", "br", "mx", "in", "jp"];
const LENGTH: usize = 25;
/// YouTube Music refuses searches from a connection that sends many at once.
const AT_ONCE: usize = 2;
/// Fewer finds than this make no shelf.
const FEWEST: usize = 5;

/// A chart is a few kilobytes, so a slow answer is given up on.
static AGENT: LazyLock<Agent> = LazyLock::new(|| {
    let agent = Agent::config_builder().user_agent(USER_AGENT);
    let patience = Some(Duration::from_secs(6));
    agent.timeout_global(patience).build().into()
});

#[derive(Clone, Debug)]
struct Entry {
    title: String,
    artist: String,
    /// False for compilations: Apple links no artist page.
    one_artist: bool,
}

impl Entry {
    fn lead(&self) -> &str {
        let ends = [",", "&", " feat", " ft."];
        let end = ends.iter().filter_map(|m| self.artist.find(m)).min();
        self.artist[..end.unwrap_or(self.artist.len())].trim()
    }

    /// The same for every country's spelling of one song.
    fn key(&self) -> String {
        let core = Title::read(&self.title, self.lead()).core;
        format!("{core}|{}", self.lead().to_lowercase())
    }

    fn query(&self) -> String {
        let title = self.title.split(" (").next().unwrap_or_default();
        match self.lead() {
            "Various Artists" => title.to_owned(),
            artist => format!("{title} {artist}"),
        }
    }

    fn titles(&self, found: &str) -> bool {
        Title::read(found, self.lead()).core == Title::read(&self.title, self.lead()).core
    }
}

fn parse(body: &Value) -> Vec<Entry> {
    let rows = body["feed"]["results"].as_array();
    let entry = |row: &Value| {
        Some(Entry {
            title: row["name"].as_str()?.to_owned(),
            artist: row["artistName"].as_str()?.to_owned(),
            one_artist: !row["artistUrl"].is_null(),
        })
    };
    rows.into_iter()
        .flatten()
        .filter_map(entry)
        .take(LENGTH)
        .collect()
}

/// An entry scores more the higher it ranks and the more charts it is on.
fn merge(charts: &[Vec<Entry>]) -> Vec<Entry> {
    let mut scored: Vec<(Entry, usize)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for chart in charts {
        for (rank, entry) in chart.iter().enumerate() {
            let index = *at.entry(entry.key()).or_insert(scored.len());
            if index == scored.len() {
                scored.push((entry.clone(), 0));
            }
            scored[index].1 += LENGTH.saturating_sub(rank);
        }
    }
    scored.sort_by_key(|(_, score)| std::cmp::Reverse(*score));
    scored.into_iter().take(LENGTH).map(|(e, _)| e).collect()
}

fn fetch(country: &str, kind: &str) -> Vec<Entry> {
    let address = format!(
        "https://rss.marketingtools.apple.com/api/v2/{country}/music/most-played/{LENGTH}/{kind}.json"
    );
    let read = AGENT
        .get(&address)
        .call()
        .and_then(|mut reply| reply.body_mut().read_json::<Value>());
    read.map(|body| parse(&body)).unwrap_or_default()
}

fn worldwide(kind: &str) -> Vec<Vec<Entry>> {
    thread::scope(|scope| {
        let asked: Vec<_> = COUNTRIES
            .iter()
            .map(|country| scope.spawn(move || fetch(country, kind)))
            .collect();
        asked.into_iter().filter_map(|a| a.join().ok()).collect()
    })
}

/// Each entry as `find` sees it on YouTube Music, a few at a time, without repeats. The
/// first failed search ends the round, so a refusal isn't answered with more searches.
fn look_up(
    entries: &[Entry],
    find: impl Fn(&Entry) -> Result<Option<Item>> + Sync,
) -> Result<Vec<Item>> {
    let mut found: Vec<Item> = Vec::new();
    let mut failed = None;
    for some in entries.chunks(AT_ONCE) {
        let answers: Vec<Result<Option<Item>>> = thread::scope(|scope| {
            let find = &find;
            let asked: Vec<_> = some.iter().map(|e| scope.spawn(move || find(e))).collect();
            asked.into_iter().filter_map(|a| a.join().ok()).collect()
        });
        for answer in answers {
            match answer {
                Ok(Some(item)) if found.iter().all(|known| known.id != item.id) => {
                    found.push(item);
                }
                Ok(_) => {}
                Err(problem) => failed = Some(problem),
            }
        }
        if failed.is_some() {
            break;
        }
    }
    match failed {
        Some(problem) if found.len() < FEWEST => Err(problem),
        _ if found.len() < FEWEST => Ok(Vec::new()),
        _ => Ok(found),
    }
}

impl YouTube {
    /// The songs most played across several countries. Some fifty searches together
    /// with the albums, so the caller keeps the answer for the day.
    pub fn chart_songs(&self) -> Result<Vec<Item>> {
        look_up(&merge(&worldwide("songs")), |entry| {
            let found = self.search_songs(&entry.query())?;
            let track = found
                .into_iter()
                .find(|t| entry.titles(&t.title) && shares_artist(entry.lead(), &t.artist_line()));
            Ok(track.map(|track| Item::song(&track)))
        })
    }

    /// The albums most played across several countries, compilations left out.
    pub fn chart_albums(&self) -> Result<Vec<Item>> {
        let mut charts = worldwide("albums");
        charts.iter_mut().for_each(|c| c.retain(|e| e.one_artist));
        look_up(&merge(&charts), |entry| {
            let found = self.search_albums(&entry.query())?;
            let mut same = found.into_iter().filter(|a| entry.titles(&a.title));
            let Some(first) = same.next() else {
                return Ok(None);
            };
            let theirs = |a: &Item| a.subtitle.contains(entry.lead());
            Ok(match theirs(&first) {
                true => Some(first),
                false => same.find(theirs).or(Some(first)),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_song_on_more_charts_ranks_higher() {
        let row = |name: &str| json!({ "name": name, "artistName": "A & B", "artistUrl": "u" });
        let chart = |names: &[&str]| {
            let rows: Vec<Value> = names.iter().map(|n| row(n)).collect();
            parse(&json!({ "feed": { "results": rows } }))
        };
        let merged = merge(&[chart(&["One", "Two"]), chart(&["Two"])]);
        let titles: Vec<&str> = merged.iter().map(|e| e.title.as_str()).collect();
        assert_eq!(titles, ["Two", "One"]);
        assert_eq!(merged[0].query(), "Two A");
    }
}
