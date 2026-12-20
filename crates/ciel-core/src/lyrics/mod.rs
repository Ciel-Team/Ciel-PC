//! Finds a song's lyrics. Every provider is asked at the same moment, and their answers are
//! taken in the chosen order, so a quick one never beats a better one.

mod by_line;
mod envelope;
pub mod lrc;
mod model;
mod providers;
mod sources;
mod translate;
mod ttml;
mod web;

use std::{
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{Receiver, channel},
    },
    thread,
    time::{Duration, Instant},
};

pub use model::{Line, Part, Word};
pub use sources::{Query, Settings, Source};
pub use translate::{Change, change};

use crate::youtube::YouTube;
use web::Web;

/// How long BiniLyrics has to name the recording before the others are asked without.
const NAMING: Duration = Duration::from_millis(2500);
/// How long an answer is kept, "nobody has it" included, and how many.
const KEPT: Duration = Duration::from_secs(12 * 60 * 60);
const MOST_KEPT: usize = 100;

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub source: Source,
    pub lines: Vec<Line>,
}

impl Found {
    pub fn new(source: Source, lines: Vec<Line>) -> Option<Self> {
        let empty = lines.iter().all(Line::is_gap) || model::is_notice(&lines);
        let lines = lines.into_iter().map(model::with_backing);
        (!empty).then(|| Self {
            source,
            lines: lines.collect(),
        })
    }

    pub fn by_words(&self) -> bool {
        self.lines.iter().any(|line| !line.words.is_empty())
    }

    pub fn timed(&self) -> bool {
        self.lines.iter().any(|line| line.from > 0) || self.by_words()
    }
}

/// How one provider's search goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Asked,
    Found,
    Missing,
}

type Tell = Arc<dyn Fn(Source, State) + Send + Sync>;
type Key = (Query, Vec<Source>, bool);

#[derive(Default)]
pub struct Finder {
    /// Oldest first.
    kept: Mutex<Vec<(Key, Instant, Option<Found>)>>,
}

impl Finder {
    /// Takes seconds, so call it away from the window.
    pub fn find(
        &self,
        youtube: Option<&YouTube>,
        query: Query,
        sources: Vec<Source>,
        prefer_words: bool,
        tell: Tell,
    ) -> Option<Found> {
        let key = (query, sources, prefer_words);
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.retain(|(_, at, _)| at.elapsed() < KEPT);
        if let Some((_, _, found)) = kept.iter().find(|(known, _, _)| *known == key) {
            return found.clone();
        }
        drop(kept);
        let found = ask(youtube, key.0.clone(), &key.1, prefer_words, tell);
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        if kept.len() >= MOST_KEPT {
            kept.remove(0);
        }
        kept.push((key, Instant::now(), found.clone()));
        found
    }
}

/// Runs a search of its own; what it finds arrives later.
fn start<T: Send + 'static>(search: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (send, receive) = channel();
    thread::spawn(move || send.send(search()));
    receive
}

fn ask(
    youtube: Option<&YouTube>,
    mut query: Query,
    sources: &[Source],
    prefer_words: bool,
    tell: Tell,
) -> Option<Found> {
    let web = Arc::new(Web::new());
    let mut named = None;
    if sources.contains(&Source::Bini) {
        let (web, query) = (web.clone(), query.clone());
        let naming = start(move || providers::identify(&web, &query));
        named = naming.recv_timeout(NAMING).ok().flatten();
    }
    let isrc = named.as_ref().map(|hit| hit.isrc.clone());
    query.isrc = isrc.filter(|isrc| !isrc.is_empty());

    let search = |source: Source| {
        let (web, query, named) = (web.clone(), query.clone(), named.clone());
        let (youtube, tell) = (youtube.cloned(), tell.clone());
        start(move || {
            tell(source, State::Asked);
            let lines = match source {
                Source::LrcRed => providers::lrc_red(&web, &query),
                Source::Bini => providers::bini(&web, &query, named),
                Source::BetterLyrics => providers::better_lyrics(&web, &query, ""),
                Source::BetterLyricsPortato => providers::better_lyrics(&web, &query, "qq/"),
                Source::LyricsPlus => providers::lyrics_plus(&web, &query),
                Source::Unison => providers::unison(&web, &query),
                Source::YoutubeCaptions => youtube.and_then(|y| y.captions(&query.id).ok()),
                Source::YoutubeMusic => youtube.and_then(|y| y.lyrics(&query.id).ok()),
                Source::Kugou => by_line::kugou(&web, &query),
                Source::Lrclib => by_line::lrclib(&web, &query),
                Source::Genius => by_line::genius(&web, &query),
            };
            let found = Found::new(source, lines.unwrap_or_default());
            let state = found.as_ref().map_or(State::Missing, |_| State::Found);
            tell(source, state);
            found
        })
    };
    // Genius has no times, so it is only asked when everybody before it has nothing.
    let asked: Vec<_> = sources
        .iter()
        .map(|source| {
            (
                *source,
                (*source != Source::Genius).then(|| search(*source)),
            )
        })
        .collect();
    choose(asked, prefer_words, search)
}

fn choose(
    asked: Vec<(Source, Option<Receiver<Option<Found>>>)>,
    prefer_words: bool,
    search: impl Fn(Source) -> Receiver<Option<Found>>,
) -> Option<Found> {
    let (mut by_line, mut plain) = (None, None);
    for (source, answer) in asked {
        if answer.is_none() && (by_line.is_some() || plain.is_some()) {
            continue;
        }
        let answer = answer.unwrap_or_else(|| search(source));
        let Some(found) = answer.recv().ok().flatten() else {
            continue;
        };
        if found.by_words() || (found.timed() && !prefer_words) {
            return Some(found);
        }
        let place = if found.timed() {
            &mut by_line
        } else {
            &mut plain
        };
        place.get_or_insert(found);
    }
    by_line.or(plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(source: Source, from: i64, words: bool) -> Option<Found> {
        let mut line = Line::plain(from, "la");
        if words {
            let part = Part {
                from,
                to: from + 1,
                text: "la".into(),
            };
            line = Line::sung(from, vec![Word(vec![part])]);
        }
        Found::new(source, vec![line])
    }

    fn chosen(answers: Vec<(Source, Option<Found>)>, prefer_words: bool) -> Option<Source> {
        let asked = answers.into_iter().map(|(source, answer)| {
            let late = source == Source::LrcRed;
            let wait = Duration::from_millis(if late { 50 } else { 0 });
            let search = start(move || {
                thread::sleep(wait);
                answer
            });
            (source, Some(search))
        });
        let mut asked: Vec<_> = asked.collect();
        asked.push((Source::Genius, None));
        let genius = |_| start(|| found(Source::Genius, 0, false));
        choose(asked, prefer_words, genius).map(|found| found.source)
    }

    #[test]
    fn takes_answers_in_order() {
        use Source::{Bini, Kugou, LrcRed, Lrclib};
        let words = |source| (source, found(source, 5, true));
        let lines = |source| (source, found(source, 5, false));
        let plain = |source| (source, found(source, 0, false));
        // The first is slower, and still wins.
        assert_eq!(
            chosen(vec![words(LrcRed), words(Bini)], false),
            Some(LrcRed)
        );
        assert_eq!(chosen(vec![lines(Kugou), words(Bini)], false), Some(Kugou));
        assert_eq!(chosen(vec![lines(Kugou), words(Bini)], true), Some(Bini));
        assert_eq!(chosen(vec![plain(Lrclib), lines(Kugou)], true), Some(Kugou));
        assert_eq!(chosen(vec![plain(Lrclib)], false), Some(Lrclib));
        assert_eq!(chosen(vec![(Bini, None)], false), Some(Source::Genius));
    }
}
