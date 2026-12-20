//! The phone's `PlaylistIntelligenceTest`, case for case.

use std::collections::HashSet;

use super::{
    rank::{Candidate, Hit, allowed, select},
    *,
};
use crate::model::{Named, Track};

const RAINY: &str = "Make me a 50-song playlist for a rainy late-night drive. Alternative R&B, UK garage, \
    atmospheric electronic soul, deep bass, warm vocals, mostly underground artists. Avoid obvious chart hits, \
    don't repeat artists too often, start mellow and gradually build energy. Include discoveries I probably haven't heard.";

fn song(id: &str, title: &str, artist: &str) -> Track {
    Track {
        video_id: id.into(),
        title: title.into(),
        artists: vec![Named {
            name: artist.into(),
            id: None,
        }],
        duration_sec: Some(200.0),
        ..Track::default()
    }
}

#[test]
fn parses_the_plan_example() {
    let b = parse(RAINY);
    assert_eq!(b.count, 50);
    assert!(
        b.genres.contains(&"alternative r&b".into()),
        "{:?}",
        b.genres
    );
    assert!(b.genres.contains(&"uk garage".into()), "{:?}", b.genres);
    assert!(
        b.moods.contains(&"rainy".into()) && b.moods.contains(&"late-night drive".into()),
        "{:?}",
        b.moods
    );
    assert!(!b.avoid.contains(&"mellow".into()), "{:?}", b.avoid);
    assert_eq!(b.energy, Curve::Build);
    assert_eq!(b.max_per_artist, 2);
    assert!(b.underground > 0.7 && b.discovery > 0.7);
    assert_eq!(b.title, "Rainy late-night drive");
    assert!(b.seed_artists.is_empty(), "{:?}", b.seed_artists);
}

#[test]
fn duration_seeds_and_exclusions() {
    let b =
        parse("Two hours of jazz like Kamasi Washington and Nubya Garcia, no Kenny G, clean only");
    assert_eq!(b.minutes, Some(120));
    assert_eq!(b.seed_artists, ["Kamasi Washington", "Nubya Garcia"]);
    assert_eq!(b.avoid_artists, ["Kenny G"]);
    assert!(b.clean);
}

#[test]
fn conflicts_are_noted_and_counts_clamped() {
    let mut b = parse("x");
    (b.title, b.count, b.genres, b.avoid) =
        (" ".into(), 900, vec!["house".into()], vec!["House".into()]);
    let b = b.validated();
    assert_eq!(b.count, MAX_COUNT);
    assert!(b.genres.is_empty() && !b.notes.is_empty());
    assert_eq!(b.title, "New mix");
}

#[test]
fn underground_is_not_searched_for_literally() {
    let b = parse(RAINY);
    assert!(
        plan(&b).iter().all(|q| !q.text.contains("underground")),
        "{:?}",
        plan(&b)
    );
}

#[test]
fn song_searches_leave_moods_out() {
    let b = parse("20 songs for a rainy night, alternative rnb and uk garage");
    assert!(
        b.genres.contains(&"alternative rnb".into()),
        "{:?}",
        b.genres
    );
    assert!(
        plan(&b)
            .iter()
            .filter(|q| q.kind == QueryKind::Songs)
            .all(|q| !q.text.contains("rainy"))
    );
}

#[test]
fn compilations_are_not_songs() {
    let brief = parse("p");
    let ok = |title: &str| allowed(&brief, &song("x", title, "A"));
    assert!(!ok(
        "UK Garage Mix | Midnight Neon Drive | 1 Hour UKG & Bass"
    ));
    assert!(!ok("Chill RnB Full Album"));
    assert!(ok("Wifey"));
    assert!(ok("Mixed Emotions"));
    assert!(!ok("Ithu Oru Ponmalai - UK Garage Mix"));
    assert!(!ok("Let Me Love You (House Club Version)"));
    assert!(ok("Open Hearts (Single Version)"));
}

#[test]
fn nothing_recognised_still_plans_a_search() {
    let b = parse("songs for staring at the ceiling");
    assert!(!b.notes.is_empty() && !plan(&b).is_empty());
}

#[test]
fn artists_are_capped_and_spread_and_meaning_counts() {
    let mut b = parse("10 songs of house, don't repeat artists too often");
    b.count = 6;
    let queries = plan(&b);
    let pool: Vec<Candidate> = ["A", "B", "C"]
        .iter()
        .flat_map(|artist| {
            (0..4).map(move |i| {
                song(
                    &format!("{artist}{i}"),
                    &format!("Song {artist}{i}"),
                    artist,
                )
            })
        })
        .enumerate()
        .map(|(rank, track)| Candidate {
            track,
            hits: vec![Hit { query: 0, rank }],
        })
        .collect();
    let picked = rank::order(
        &b,
        select(
            &b,
            &queries,
            &pool,
            &Taste::default(),
            &[],
            &[],
            &HashSet::new(),
        ),
    );
    assert_eq!(picked.len(), 6);
    for artist in ["A", "B", "C"] {
        assert_eq!(
            picked
                .iter()
                .filter(|d| d.track.artists[0].name == artist)
                .count(),
            2
        );
    }
    assert!(
        picked
            .windows(2)
            .all(|w| w[0].track.artists[0].name != w[1].track.artists[0].name)
    );
    // A search close in meaning lifts what it found.
    let close = select(
        &b,
        &queries,
        &pool,
        &Taste::default(),
        &[0.9],
        &[],
        &HashSet::new(),
    );
    assert!(close[0].score > picked.iter().map(|d| d.score).fold(0.0, f32::max));
}
