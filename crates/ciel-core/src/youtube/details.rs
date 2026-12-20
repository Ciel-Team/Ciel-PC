//! What "Song Info" shows, and the pages a song belongs to.

use std::sync::LazyLock;

use anyhow::{Context, Result};
use icu_normalizer::DecomposingNormalizerBorrowed;
use regex::Regex;
use serde_json::{Value, json};

use super::{
    YouTube,
    client::persist,
    panel,
    read::{filled, find, find_all, list, string, text},
};
use crate::{
    model::{Kind, Track},
    picks::year,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Info {
    pub album: Option<String>,
    /// A full date, or only the year.
    pub released: Option<String>,
    pub views: Option<String>,
    pub likes: Option<String>,
    pub comments: Option<String>,
    /// Who did what: a role, then names.
    pub credits: Vec<(String, String)>,
    /// Something couldn't be asked, so trying again may tell more.
    pub partial: bool,
}

impl YouTube {
    pub fn info(&self, track: &Track) -> Info {
        let id = &track.video_id;
        let watch = self.ask_site("player", watching(id));
        let next = self.ask_site("next", watching(id));
        let credits = self.page(&format!("MPTC{id}"));
        let album = self.album_of(track);

        let (views, date) = watch
            .as_ref()
            .map_or((None, None), |reply| watched(reply, id));
        let (likes, comments) = next.as_ref().map_or((None, None), opinions);
        let year = album.as_ref().ok().and_then(|(_, year)| year.clone());
        Info {
            partial: watch.is_err() || next.is_err() || album.is_err(),
            album: album.ok().and_then(|(name, _)| name),
            released: date.or(year),
            views,
            likes,
            comments,
            credits: credits.as_ref().map(read_credits).unwrap_or_default(),
        }
    }

    /// The album's name, and the year it came out.
    fn album_of(&self, track: &Track) -> Result<(Option<String>, Option<String>)> {
        let named = match &track.album {
            Some(album) if album.id.is_some() => Some(album.clone()),
            album => self.links(&track.video_id)?.album.or(album.clone()),
        };
        let Some(album) = named else {
            return Ok((None, None));
        };
        let released = match &album.id {
            Some(id) => {
                let page = self.album(id)?;
                match year(&format!("{} • {}", page.subtitle, page.meta)) {
                    0 => None,
                    year => Some(year.to_string()),
                }
            }
            None => None,
        };
        Ok((Some(album.name), released))
    }

    /// The song with its artists' and album's pages, which some lists leave out.
    pub fn links(&self, id: &str) -> Result<Track> {
        let reply = self.call("next", json!({ "videoId": id }))?;
        panel::watched(id, &reply).context("YouTube Music doesn’t say")
    }

    /// The artist with exactly this name, whatever its accents and capitals.
    pub fn artist_named(&self, name: &str) -> Result<Option<String>> {
        let found = self.search(name)?;
        let same = found.top.into_iter().chain(found.artists).find(|item| {
            item.kind == Kind::Artist
                && item.id.starts_with("UC")
                && plain(&item.title) == plain(name)
        });
        Ok(same.map(|item| item.id))
    }

    /// Asks YouTube's own site, always as a signed-out visitor.
    pub(super) fn ask_site(&self, endpoint: &str, mut body: Value) -> Result<Value> {
        body["context"] = json!({ "client": {
            "clientName": "WEB",
            "clientVersion": "2.20251006.01.00",
            "hl": "en",
            "gl": self.country,
            "visitorData": self.visitor(),
        }});
        let url = format!("https://www.youtube.com/youtubei/v1/{endpoint}?prettyPrint=false");
        let reply = persist(|| {
            let mut answer = self.agent.post(&url).send_json(&body)?;
            answer.body_mut().read_json()
        });
        Ok(reply?)
    }
}

fn watching(id: &str) -> Value {
    json!({ "videoId": id, "contentCheckOk": true, "racyCheckOk": true })
}

/// Without accents, capitals or extra spaces.
pub fn plain(name: &str) -> String {
    let apart = DecomposingNormalizerBorrowed::new_nfd().normalize(name);
    let bare: String = apart
        .chars()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .collect();
    let words: Vec<&str> = bare.split_whitespace().collect();
    words.join(" ").to_lowercase()
}

fn watched(reply: &Value, id: &str) -> (Option<String>, Option<String>) {
    static DATE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?im)^\s*Released on:\s*(\d{4}-\d{2}-\d{2})\s*$").expect("it is fixed")
    });
    let about = &reply["videoDetails"];
    if about["videoId"] != id {
        return (None, None);
    }
    let words = about["shortDescription"].as_str().unwrap_or_default();
    let date = DATE.captures(words).map(|found| found[1].to_owned());
    (about["viewCount"].as_str().map(short_count), date)
}

/// How many likes and comments, as YouTube words them.
fn opinions(reply: &Value) -> (Option<String>, Option<String>) {
    let counted = |text: String| text.contains(|c: char| c.is_ascii_digit()).then_some(text);
    let likes = find_all(reply, "likeButtonViewModel")
        .into_iter()
        .flat_map(|like| find_all(like, "buttonViewModel"))
        .find_map(|button| counted(string(&button["title"])?.trim().to_owned()));
    let panel = find_all(reply, "engagementPanelSectionListRenderer")
        .into_iter()
        .filter(|panel| {
            let name = "engagement-panel-comments-section";
            panel["targetId"] == name || panel["panelIdentifier"] == name
        })
        .map(|panel| &find(panel, "engagementPanelTitleHeaderRenderer")["contextualInfo"]);
    let comments = [
        &find(reply, "commentsHeaderRenderer")["countText"],
        &find(reply, "commentsEntryPointHeaderRenderer")["commentCount"],
    ];
    let comments = comments
        .into_iter()
        .chain(panel)
        .find_map(|node| counted(text(node)));
    (
        likes.map(|n| short_count(&n)),
        comments.map(|n| short_count(&n)),
    )
}

fn read_credits(reply: &Value) -> Vec<(String, String)> {
    let mut credits = Vec::new();
    for section in find_all(reply, "dismissableDialogContentSectionRenderer") {
        let role = text(&section["title"]);
        let role = role.trim_end_matches(':').trim().to_owned();
        let names = names(&section["subtitle"]);
        if !role.is_empty()
            && !names.is_empty()
            && !credits.contains(&(role.clone(), names.clone()))
        {
            credits.push((role, names));
        }
    }
    credits
}

fn names(node: &Value) -> String {
    let all = match node["runs"].as_array() {
        Some(_) => text(node),
        None => list(node).iter().map(text).collect(),
    };
    let parts = all.split(['\n', '•', '·']).map(str::trim);
    let names: Vec<String> = parts.filter_map(|name| filled(name.to_owned())).collect();
    names.join(", ")
}

/// 950, 1.2K, 100K, 2.3M. Cut off rather than rounded, so 999,999 is never "1000K".
fn short_count(number: &str) -> String {
    let Ok(n) = number.trim().parse::<u64>() else {
        return number.to_owned();
    };
    let sizes = [(1_000_000_000, "B"), (1_000_000, "M"), (1_000, "K")];
    let Some((unit, letter)) = sizes.into_iter().find(|(unit, _)| n >= *unit) else {
        return n.to_string();
    };
    match (n / unit, n % unit * 10 / unit) {
        (whole, tenth) if whole >= 10 || tenth == 0 => format!("{whole}{letter}"),
        (whole, tenth) => format!("{whole}.{tenth}{letter}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortens_counts_without_rounding_up() {
        for (number, shown) in [
            ("950", "950"),
            ("1234", "1.2K"),
            ("1000", "1K"),
            ("100000", "100K"),
            ("999999", "999K"),
            ("2345678", "2.3M"),
            ("1.1K", "1.1K"),
        ] {
            assert_eq!(short_count(number), shown);
        }
    }

    #[test]
    fn names_match_whatever_their_accents() {
        assert_eq!(
            plain(" Björk  Guðmundsdóttir"),
            plain("bjork guðmundsdottir")
        );
        assert_ne!(plain("Air"), plain("Airbag"));
    }

    #[test]
    fn reads_what_the_site_says() {
        let words = "Provided to YouTube\n\nReleased on: 1997-06-16\n\nProducer: N";
        let reply = json!({ "videoDetails": {
            "videoId": "abc", "viewCount": "1234", "shortDescription": words,
        }});
        let read = (Some("1.2K".to_owned()), Some("1997-06-16".to_owned()));
        assert_eq!(watched(&reply, "abc"), read);
        assert_eq!(watched(&reply, "other"), (None, None));

        let reply = json!({
            "likeButtonViewModel": { "buttonViewModel": { "title": "12K" } },
            "commentsEntryPointHeaderRenderer": { "commentCount": { "simpleText": "531" } },
        });
        let read = (Some("12K".to_owned()), Some("531".to_owned()));
        assert_eq!(opinions(&reply), read);

        let reply = json!({ "dismissableDialogContentSectionRenderer": {
            "title": { "runs": [{ "text": "Written by:" }] },
            "subtitle": { "runs": [{ "text": "Thom\n" }, { "text": "Jonny" }] },
        }});
        let read = ("Written by".to_owned(), "Thom, Jonny".to_owned());
        assert_eq!(read_credits(&reply), [read]);
    }
}
