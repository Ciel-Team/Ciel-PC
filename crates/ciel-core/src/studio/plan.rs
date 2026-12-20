//! Which searches to run for a brief: the phone's `QueryPlanner`.

use std::collections::HashSet;

use super::{
    Brief, Curve,
    lexicon::energy_of_all,
    rank::{Query, QueryKind},
};

fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn push(out: &mut Vec<Query>, text: String, kind: QueryKind, energy: Option<f32>, weight: f32) {
    out.push(Query {
        text: tidy(&text),
        kind,
        energy,
        weight,
    });
}

pub fn plan(brief: &Brief) -> Vec<Query> {
    let mut out = Vec::new();
    let mood_energy = energy_of_all(&brief.moods);
    let scene = brief
        .moods
        .iter()
        .take(2)
        .cloned()
        .collect::<Vec<_>>()
        .join(" ");
    let era = brief
        .era
        .as_ref()
        .map(|e| format!(" {e}"))
        .unwrap_or_default();
    let genres = if brief.genres.is_empty() {
        vec![String::new()]
    } else {
        brief.genres.clone()
    };
    for (i, genre) in genres.iter().take(5).enumerate() {
        let weight = 1.0 - i as f32 * 0.08;
        if !scene.is_empty() {
            push(
                &mut out,
                format!("{scene} {genre}{era}"),
                QueryKind::Playlists,
                mood_energy,
                weight,
            );
        }
        if !genre.is_empty() {
            push(
                &mut out,
                format!("{genre}{era}"),
                QueryKind::Songs,
                mood_energy,
                weight * 0.9,
            );
            push(
                &mut out,
                format!("{genre}{era}"),
                QueryKind::Playlists,
                mood_energy,
                weight * 0.75,
            );
        }
    }
    if brief.energy != Curve::Steady {
        let genre = brief.genres.first().unwrap_or(&scene);
        push(
            &mut out,
            format!("mellow {genre}"),
            QueryKind::Playlists,
            Some(0.2),
            0.7,
        );
        push(
            &mut out,
            format!("upbeat {genre}"),
            QueryKind::Playlists,
            Some(0.8),
            0.7,
        );
    }
    for mood in brief.moods.iter().skip(2).take(2) {
        let genre = brief.genres.first().cloned().unwrap_or_default();
        push(
            &mut out,
            format!("{mood} {genre}"),
            QueryKind::Playlists,
            energy_of_all(std::slice::from_ref(mood)),
            0.6,
        );
    }
    for artist in brief.seed_artists.iter().take(4) {
        push(
            &mut out,
            artist.clone(),
            QueryKind::ArtistRadio,
            mood_energy,
            0.95,
        );
    }
    if out.is_empty() && !brief.prompt.is_empty() {
        let text: String = brief.prompt.chars().take(80).collect();
        push(&mut out, text.clone(), QueryKind::Playlists, None, 1.0);
        push(&mut out, text, QueryKind::Songs, None, 0.8);
    }
    let mut seen = HashSet::new();
    out.retain(|q| !q.text.is_empty() && seen.insert((q.kind, q.text.to_lowercase())));
    out
}
