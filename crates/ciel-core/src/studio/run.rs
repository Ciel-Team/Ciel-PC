//! Studio's searches, four at a time on YouTube Music, and the playlist they add up to:
//! the phone's `PlaylistEngine` with its three YouTube providers.

use std::{
    collections::{HashMap, HashSet},
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
    thread,
};

use super::{
    Brief,
    rank::{self, Candidate, Draft, Hit, Query, QueryKind, Taste},
};
use crate::{model::Track, youtube::YouTube};

/// How alike in meaning the description is to each search, 0 to 1, if Ciel can tell.
pub type Scorer<'a> = &'a (dyn Fn(&str, &[String]) -> Option<Vec<f32>> + Sync);

pub struct Progress {
    pub searched: usize,
    pub searches: usize,
    pub found: usize,
}

const AT_ONCE: usize = 4;
const LISTS_PER_SEARCH: usize = 2;

/// The playlist for a brief, keeping `locked` and leaving out `excluded` videos.
pub fn generate(
    youtube: &YouTube,
    brief: &Brief,
    taste: &Taste,
    scorer: Option<Scorer>,
    locked: &[Draft],
    excluded: &HashSet<String>,
    progress: &(dyn Fn(Progress) + Sync),
) -> Vec<Draft> {
    let queries = super::plan(brief);
    let per_query = (brief.count * 2 / queries.len().max(1)).clamp(15, 40);
    let pool: Mutex<(Vec<Candidate>, HashMap<String, usize>)> = Mutex::default();
    let (next, searched) = (AtomicUsize::new(0), AtomicUsize::new(0));
    thread::scope(|scope| {
        for _ in 0..AT_ONCE {
            scope.spawn(|| {
                while let Some(query) = queries.get(next.fetch_add(1, Relaxed)) {
                    let at = queries
                        .iter()
                        .position(|q| std::ptr::eq(q, query))
                        .unwrap_or(0);
                    let found = discover(youtube, query, per_query).unwrap_or_else(|problem| {
                        eprintln!("studio: “{}”: {problem:#}", query.text);
                        Vec::new()
                    });
                    let mut pool = pool.lock().unwrap_or_else(PoisonError::into_inner);
                    for (rank, track) in found.into_iter().enumerate() {
                        add(&mut pool, track, Hit { query: at, rank });
                    }
                    let searched = searched.fetch_add(1, Relaxed) + 1;
                    progress(Progress {
                        searched,
                        searches: queries.len(),
                        found: pool.0.len(),
                    });
                }
            });
        }
    });
    let (pool, _) = pool.into_inner().unwrap_or_else(PoisonError::into_inner);
    let texts: Vec<String> = queries.iter().map(|q| q.text.clone()).collect();
    let semantic = scorer
        .and_then(|score| score(&brief.prompt, &texts))
        .unwrap_or_default();
    let picked = rank::select(brief, &queries, &pool, taste, &semantic, locked, excluded);
    rank::order(brief, picked)
}

fn add((pool, index): &mut (Vec<Candidate>, HashMap<String, usize>), track: Track, hit: Hit) {
    if track.video_id.is_empty() {
        return;
    }
    match index.get(&rank::identity(&track)) {
        Some(&at) => pool[at].hits.push(hit),
        None => {
            index.insert(rank::identity(&track), pool.len());
            pool.push(Candidate {
                track,
                hits: vec![hit],
            });
        }
    }
}

fn discover(youtube: &YouTube, query: &Query, limit: usize) -> anyhow::Result<Vec<Track>> {
    Ok(match query.kind {
        QueryKind::Songs => youtube
            .search_songs(&query.text)?
            .into_iter()
            .take(limit)
            .collect(),
        QueryKind::Playlists => {
            let found = youtube.search(&query.text)?;
            let lists: Vec<_> = found.playlists.iter().take(LISTS_PER_SEARCH).collect();
            let each = (limit / lists.len().max(1)).max(8);
            let pages: Vec<Vec<Track>> = lists
                .iter()
                .filter_map(|list| youtube.playlist(&list.id).ok())
                .map(|page| {
                    let mut tracks = page.data.tracks;
                    fastrand::shuffle(&mut tracks);
                    tracks.truncate(each);
                    tracks
                })
                .collect();
            // Taken in turns, so one list doesn't fill the search.
            let longest = pages.iter().map(Vec::len).max().unwrap_or(0);
            let mut out = Vec::new();
            for i in 0..longest {
                out.extend(pages.iter().filter_map(|page| page.get(i).cloned()));
            }
            out.truncate(limit);
            out
        }
        QueryKind::ArtistRadio => {
            let wanted = query.text.to_lowercase();
            let songs = youtube.search_songs(&query.text)?;
            let Some(seed) = songs
                .iter()
                .find(|s| s.artist_line().to_lowercase().contains(&wanted))
            else {
                return Ok(Vec::new());
            };
            let radio = youtube.radio(&seed.video_id)?;
            radio
                .candidates
                .into_iter()
                .filter(|c| !c.is_video)
                .map(|c| c.track)
                .take(limit)
                .collect()
        }
    })
}
