//! Where a song's best part starts: the stretch people replay most, or else the chorus.
//! Times are milliseconds. The same reading as the Android app's `BestPart`.

use serde_json::{Value, json};

use super::{YouTube, read::find_all};
use crate::lyrics::Line;

const SKIP_HEAD: i64 = 5_000;
const SKIP_TAIL: i64 = 30_000;
const MIN_SONG: i64 = 60_000;
const MIN_MARKERS: usize = 10;
/// How far, and by how much, a stretch has to stand above what is around it.
const MIN_RISE: f32 = 0.08;
const MIN_LIFT: f32 = 0.03;
const SMOOTH_HALF: f64 = 4_500.0;
const TREND_HALF: f64 = 45_000.0;
const TREND_FLOOR: f32 = 0.05;

/// How long each part of the song is, and how much each one is replayed.
struct Heatmap {
    part: i64,
    heat: Vec<f32>,
}

impl YouTube {
    /// Where to jump to; `None` when neither the replays nor the words say. `video` is
    /// none for a song YouTube doesn't have.
    pub fn best_part(&self, video: Option<&str>, duration: i64, lines: &[Line]) -> Option<i64> {
        let reply = video.and_then(|id| self.ask_site("next", json!({ "videoId": id })).ok());
        pick(reply.as_ref().and_then(heatmap), duration, lines)
    }
}

fn pick(heat: Option<Heatmap>, duration: i64, lines: &[Line]) -> Option<i64> {
    let measured = heat.as_ref().map_or(0, |h| h.part * h.heat.len() as i64);
    let duration = if duration > 0 { duration } else { measured };
    heat.and_then(|heat| peak(&heat, duration))
        .or_else(|| chorus(lines, duration))
        .map(|at| snap(at, lines))
}

fn heatmap(reply: &Value) -> Option<Heatmap> {
    let list = find_all(reply, "macroMarkersListEntity")
        .into_iter()
        .map(|entity| &entity["markersList"])
        .find(|list| list["markerType"] == "MARKER_TYPE_HEATMAP")?;
    let number = |value: &Value| value.as_f64().or_else(|| value.as_str()?.parse().ok());
    let mut markers: Vec<(f64, f64, f32)> = list["markers"]
        .as_array()?
        .iter()
        .filter_map(|marker| {
            let heat = number(&marker["intensityScoreNormalized"])? as f32;
            let start = number(&marker["startMillis"])?;
            let length = number(&marker["durationMillis"])?;
            Some((start, length, heat.clamp(0.0, 1.0)))
        })
        .collect();
    if markers.len() < MIN_MARKERS {
        return None;
    }
    markers.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut lengths: Vec<f64> = markers.iter().map(|marker| marker.1).collect();
    lengths.sort_by(f64::total_cmp);
    let part = lengths[lengths.len() / 2] as i64;
    let heat = markers.iter().map(|marker| marker.2).collect();
    (part > 0).then_some(Heatmap { part, heat })
}

/// The start of the stretch that stands furthest above its surroundings.
fn peak(map: &Heatmap, duration: i64) -> Option<i64> {
    let Heatmap { part, heat } = map;
    let (part, count) = (*part, heat.len());
    if duration < MIN_SONG || count < MIN_MARKERS {
        return None;
    }
    let half = ((SMOOTH_HALF / part as f64).round() as usize).max(1);
    let smooth: Vec<f32> = (0..count)
        .map(|i| {
            let near = &heat[i.saturating_sub(half)..=(i + half).min(count - 1)];
            near.iter().sum::<f32>() / near.len() as f32
        })
        .collect();
    // The first part is always replayed, so it says nothing about what follows.
    let wide = ((TREND_HALF / part as f64).round() as usize).max(3);
    let trend: Vec<f32> = (0..count)
        .map(|i| {
            let from = i.saturating_sub(wide).max(1);
            let mut around = smooth[from..=(i + wide).min(count - 1)].to_vec();
            around.sort_by(f32::total_cmp);
            around[around.len() / 2]
        })
        .collect();
    let rise = |i: usize| smooth[i] / trend[i].max(TREND_FLOOR) - 1.0;
    let head = SKIP_HEAD.max(2 * part);
    let usable = |i: usize| {
        let at = i as i64 * part;
        at >= head && at <= duration - SKIP_TAIL
    };
    let top = (0..count)
        .rev()
        .filter(|&i| usable(i))
        .max_by(|&a, &b| rise(a).total_cmp(&rise(b)))?;
    if rise(top) < MIN_RISE || smooth[top] - trend[top] < MIN_LIFT {
        return None;
    }
    let floor = rise(top) * 0.5;
    let mut start = top;
    while start > 0 && usable(start - 1) && rise(start - 1) >= floor {
        start -= 1;
    }
    let jump = (start..=top)
        .find(|&i| heat[i] / trend[i].max(TREND_FLOOR) - 1.0 >= floor)
        .unwrap_or(start);
    Some(jump as i64 * part)
}

/// The first time the most repeated line comes round, with the repeated lines leading
/// into it.
fn chorus(lines: &[Line], duration: i64) -> Option<i64> {
    if (1..MIN_SONG).contains(&duration) {
        return None;
    }
    let sung: Vec<(i64, String)> = lines
        .iter()
        .filter(|line| line.from >= 0 && !line.is_gap())
        .map(|line| {
            let words = line.text.to_lowercase();
            (
                line.from,
                words.chars().filter(|c| c.is_alphanumeric()).collect(),
            )
        })
        .collect();
    if sung.len() < 4 {
        return None;
    }
    let times = |words: &str| match words.chars().count() >= 4 {
        true => sung.iter().filter(|(_, other)| other == words).count(),
        false => 0,
    };
    let most = sung.iter().map(|(_, words)| times(words)).max()?;
    if most < 2 {
        return None;
    }
    let limit = match duration > 0 {
        true => duration - SKIP_TAIL,
        false => i64::MAX,
    };
    let first = sung
        .iter()
        .position(|(at, words)| times(words) == most && (SKIP_HEAD..=limit).contains(at))?;
    let mut start = first;
    while start > 0 && first - start < 4 {
        let (at, words) = &sung[start - 1];
        let repeats = times(words);
        if repeats < 2 || repeats + 1 < most || *at < SKIP_HEAD {
            break;
        }
        start -= 1;
    }
    Some(sung[start].0)
}

/// Just before the line being sung there, or else a second early.
fn snap(target: i64, lines: &[Line]) -> i64 {
    lines
        .iter()
        .filter(|line| !line.is_gap())
        .map(|line| line.from)
        .filter(|at| (target - 4_000..=target + 1_500).contains(at))
        .min_by_key(|at| (at - target).abs() + if *at > target { 1_500 } else { 0 })
        .map_or((target - 1_000).max(0), |at| (at - 250).max(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_most_replayed_stretch_else_the_chorus() {
        let markers: Vec<Value> = (0..100)
            .map(|i| {
                json!({
                    "startMillis": (i * 2_000).to_string(),
                    "durationMillis": "2000",
                    "intensityScoreNormalized": if (50..55).contains(&i) { 0.9 } else { 0.2 },
                })
            })
            .collect();
        let reply = json!({ "a": [{ "macroMarkersListEntity": { "markersList": {
            "markerType": "MARKER_TYPE_HEATMAP", "markers": markers,
        }}}]});
        assert_eq!(pick(heatmap(&reply), 0, &[]), Some(99_000));

        let lines: Vec<Line> = [
            (10_000, "Verse one"),
            (20_000, "Build it up"),
            (30_000, "La la land"),
            (60_000, "Verse two"),
            (80_000, "Build it up"),
            (90_000, "La la land"),
        ]
        .map(|(from, text)| Line::plain(from, text))
        .to_vec();
        assert_eq!(pick(None, 200_000, &lines), Some(19_750));
        assert_eq!(pick(None, 200_000, &lines[..3]), None);
        assert_eq!(pick(None, 30_000, &lines), None);
    }
}
