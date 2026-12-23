//! Shelves from several countries, merged into one feed.

use std::thread;

use anyhow::Result;
use serde_json::Value;

use super::{
    pages,
    read::{filled, find_all, string, text},
};
use crate::model::Shelf;

/// How many countries are asked at once.
const AT_ONCE: usize = 3;

#[derive(Default)]
pub struct Feed {
    pub shelves: Vec<Shelf>,
    /// The filters Home offers above its shelves.
    pub chips: Vec<Chip>,
    /// Which countries have more, and what asks for it.
    next: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chip {
    pub title: String,
    /// What asks YouTube for Home through this filter.
    pub params: String,
}

fn chips(reply: &Value) -> impl Iterator<Item = Chip> {
    let found = find_all(reply, "chipCloudChipRenderer").into_iter();
    found.filter_map(|chip| {
        let endpoint = &chip["navigationEndpoint"]["browseEndpoint"];
        (endpoint["browseId"] == "FEmusic_home").then_some(())?;
        Some(Chip {
            title: filled(text(&chip["text"]))?,
            params: string(&endpoint["params"]).and_then(filled)?,
        })
    })
}

impl Feed {
    pub fn has_more(&self) -> bool {
        !self.next.is_empty()
    }

    pub(super) fn read(
        countries: &[String],
        ask: impl Fn(&str) -> Result<Value> + Sync,
    ) -> Result<Self> {
        Self::gather(countries, |country| Ok((country.clone(), ask(country)?)))
    }

    pub(super) fn read_next(
        &self,
        ask: impl Fn(&str, &str) -> Result<Value> + Sync,
    ) -> Result<Self> {
        Self::gather(&self.next, |(country, token)| {
            Ok((country.clone(), ask(country, token)?))
        })
    }

    /// One country failing doesn't matter while another answers.
    fn gather<J: Sync>(
        jobs: &[J],
        ask: impl Fn(&J) -> Result<(String, Value)> + Sync,
    ) -> Result<Self> {
        let (mut regions, mut next, mut problem) = (Vec::new(), Vec::new(), None);
        let mut filters: Vec<Chip> = Vec::new();
        for jobs in jobs.chunks(AT_ONCE) {
            let answers: Vec<_> = thread::scope(|scope| {
                let asking: Vec<_> = jobs.iter().map(|job| scope.spawn(|| ask(job))).collect();
                asking.into_iter().map(|thread| thread.join()).collect()
            });
            for answer in answers.into_iter().flatten() {
                match answer {
                    Ok((country, reply)) => {
                        let shelves = pages::shelves(&reply);
                        // YouTube often offers one more part than it has.
                        let token = pages::next_shelves(&reply).filter(|_| !shelves.is_empty());
                        next.extend(token.map(|token| (country, token)));
                        for chip in chips(&reply) {
                            if filters.iter().all(|known| known.title != chip.title) {
                                filters.push(chip);
                            }
                        }
                        regions.push(shelves);
                    }
                    Err(error) => problem = Some(error),
                }
            }
        }
        match problem {
            Some(error) if regions.is_empty() => Err(error),
            _ => Ok(Self {
                shelves: merge(regions),
                chips: filters,
                next,
            }),
        }
    }
}

/// Takes turns between countries; shelves of the same name become one, without repeats.
fn merge(regions: Vec<Vec<Shelf>>) -> Vec<Shelf> {
    let longest = regions.iter().map(Vec::len).max().unwrap_or(0);
    let mut regions: Vec<_> = regions.into_iter().map(Vec::into_iter).collect();
    let mut merged: Vec<Shelf> = Vec::new();
    for _ in 0..longest {
        for shelf in regions.iter_mut().filter_map(Iterator::next) {
            let name = |shelf: &Shelf| shelf.title.trim().to_lowercase();
            let twin = merged
                .iter_mut()
                .find(|known| known.layout == shelf.layout && name(known) == name(&shelf));
            let Some(twin) = twin else {
                merged.push(shelf);
                continue;
            };
            for item in shelf.items {
                let mut known = twin.items.iter();
                if known.all(|known| (known.kind, &known.id) != (item.kind, &item.id)) {
                    twin.items.push(item);
                }
            }
        }
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Item, Kind, Layout};

    fn shelf(title: &str, ids: &[&str]) -> Shelf {
        let item = |id: &&str| Item {
            kind: Kind::Album,
            id: id.to_string(),
            ..Item::default()
        };
        Shelf {
            title: title.into(),
            strapline: None,
            layout: Layout::Square,
            items: ids.iter().map(item).collect(),
            see_all: None,
        }
    }

    #[test]
    fn takes_turns_and_merges_shelves_of_the_same_name() {
        let merged = merge(vec![
            vec![shelf("New", &["a", "b"]), shelf("Only here", &["x"])],
            vec![shelf("Local", &["y"]), shelf("new ", &["b", "c"])],
        ]);
        let shown: Vec<String> = merged
            .iter()
            .map(|s| s.items.iter().map(|i| i.id.as_str()).collect())
            .collect();
        assert_eq!(shown, ["abc", "y", "x"]);
    }
}
