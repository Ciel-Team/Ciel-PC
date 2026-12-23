//! Data for the lyrics view: the song's lyrics, the current line, and translated or
//! romanised lines.

use std::{
    collections::HashMap,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use ciel_core::{
    lyrics::{Change, Finder, Query, Source, change},
    model::Track,
};
use ciel_runtime::lyrics::{Steady, arrange, focus};
use dioxus::prelude::*;

use super::{
    moment::{Moment, Sheet},
    picker::Asked,
};
use crate::{
    panel::LyricsChoices,
    state::{Heard, use_runtime},
};

/// Lyrics for the current song; the outer `None` while still searching.
pub(super) fn use_sheet(
    picked: Signal<Option<Source>>,
    asked: Asked,
) -> Resource<Option<Arc<Sheet>>> {
    let runtime = use_runtime();
    let heard = use_context::<Heard>();
    let finder = use_context::<Arc<Finder>>();
    let track = use_memo(move || heard.now.read().track.clone());
    let LyricsChoices(choices) = use_context();
    let settings = choices.read().clone();
    use_resource(move || {
        let (track, source) = (track(), picked());
        let (online, finder) = (runtime.online().clone(), finder.clone());
        let (phones, settings) = (runtime.connect().clone(), settings.clone());
        let asked = asked.clone();
        async move {
            let track: Track = track?;
            let sheet = tokio::task::spawn_blocking(move || {
                let query = Query::new(&track);
                asked.clear();
                // As in version 2: ask a connected phone first, unless a source was
                // chosen.
                let phone = source.is_none().then(|| phones.lyrics(&query)).flatten();
                let found = phone.or_else(|| {
                    finder.find(
                        online.youtube().ok().as_ref(),
                        query,
                        source.map_or_else(|| settings.enabled(), |one| vec![one]),
                        settings.prefer_syllables,
                        Arc::new(move |source, state| asked.tell(source, state)),
                    )
                })?;
                let (timed, words) = (found.timed(), found.by_words());
                let source = found.source;
                let (lines, spans) = arrange(found.lines).into_iter().unzip();
                Some(Arc::new(Sheet {
                    id: track.video_id,
                    source,
                    lines,
                    spans,
                    timed,
                    words,
                }))
            })
            .await;
            sheet.ok().flatten()
        }
    })
}

/// Karaoke only works on lyrics timed word by word.
pub(super) fn use_singable(sheet: Memo<Option<Arc<Sheet>>>) {
    let runtime = use_runtime();
    use_effect(move || {
        let words = sheet
            .read()
            .as_ref()
            .filter(|s| s.words)
            .map(|s| s.id.clone());
        runtime.player().set_singable(words);
    });
}

/// Follows the song position and reports only when the line changes.
pub(super) fn use_moment(sheet: Memo<Option<Arc<Sheet>>>) -> Signal<Moment> {
    let runtime = use_runtime();
    let LyricsChoices(choices) = use_context();
    let mut moment = use_signal(Moment::default);
    use_future({
        let clock = runtime.player().clock.clone();
        move || {
            let clock = Arc::clone(&clock);
            async move {
                let mut steady = Steady::default();
                loop {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    let offset = choices.peek().offset_ms;
                    let Some(sheet) = sheet.peek().clone() else {
                        continue;
                    };
                    let Some((id, seconds, playing)) = clock.now() else {
                        continue;
                    };
                    if !sheet.timed || id != sheet.id {
                        continue;
                    }
                    let heard = seconds * 1000.0 - offset;
                    // shortcut: assumes normal speed; at other speeds it catches up in
                    // jumps.
                    let now = steady.step(Instant::now(), heard, playing, 1.0) as i64;
                    let line = focus(&sheet.spans, now);
                    let last = *moment.peek();
                    if line != last.line || playing != last.playing || last.moved(now) {
                        moment.set(last.next(line, now, playing));
                    }
                }
            }
        }
    });
    moment
}

/// Each line's pronunciation and translation, asked for when switched on.
pub(super) fn use_under(
    sheet: Memo<Option<Arc<Sheet>>>,
    pronounce: Signal<bool>,
    translate: Signal<bool>,
) -> Resource<Rc<HashMap<usize, Vec<String>>>> {
    use_resource(move || {
        let sheet = sheet();
        let wanted = [
            (pronounce(), Change::Pronounce),
            (translate(), Change::Translate),
        ];
        async move {
            let mut under: HashMap<usize, Vec<String>> = HashMap::new();
            let Some(sheet) = sheet else {
                return Rc::new(under);
            };
            let texts: Vec<String> = sheet.lines.iter().map(|line| line.text.clone()).collect();
            for (_, how) in wanted.into_iter().filter(|(on, _)| *on) {
                let texts = texts.clone();
                match tokio::task::spawn_blocking(move || change(&texts, how)).await {
                    Ok(Ok(lines)) => {
                        for (place, text) in lines.into_iter().enumerate() {
                            under.entry(place).or_default().push(text);
                        }
                    }
                    Ok(Err(problem)) => eprintln!("lyrics: {problem:#}"),
                    Err(problem) => eprintln!("lyrics: {problem}"),
                }
            }
            Rc::new(under)
        }
    })
}
