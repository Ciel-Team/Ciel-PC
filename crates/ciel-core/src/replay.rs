//! Replay: what was played on this computer and the totals, as in version 2. Each listen
//! is one record, in version 2's format so history carries over. A finished one is
//! appended to `replay.jsonl`, so the whole file is never rewritten.

use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
};

use anyhow::Result;
use chrono::{DateTime, Datelike, Local, NaiveTime, TimeZone, Timelike};
use serde::{Deserialize, Serialize};

use crate::model::{Named, Track};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: String,
    pub video_id: String,
    pub title: String,
    pub artist: String,
    #[serde(default)]
    pub artist_id: Option<String>,
    pub album: Option<String>,
    pub album_id: Option<String>,
    pub artwork: Option<String>,
    pub duration_sec: f64,
    /// Milliseconds since 1970.
    pub started_at: i64,
    pub listened_ms: u64,
    /// Heard long enough to count as a play.
    pub counted: bool,
}

/// Half the song, but at least 30 seconds and at most four minutes.
pub fn play_threshold(duration_sec: f64) -> u64 {
    if duration_sec > 0.0 {
        (duration_sec * 500.0).clamp(30_000.0, 240_000.0) as u64
    } else {
        30_000
    }
}

/// Only time in which the song moved on as it should counts: not a seek, nor a stall.
pub fn listened(elapsed_ms: u64, before: f64, after: f64) -> u64 {
    let advance = (after - before) * 1000.0;
    if !advance.is_finite() || advance <= 0.0 || advance > elapsed_ms as f64 + 1500.0 {
        return 0;
    }
    (advance as u64).min(elapsed_ms).min(8000)
}

impl Session {
    /// The song that was heard, to play it again.
    pub fn track(&self) -> Track {
        Track {
            video_id: self.video_id.clone(),
            title: self.title.clone(),
            artists: vec![Named {
                name: self.artist.clone(),
                id: self.artist_id.clone(),
            }],
            album: self.album.clone().map(|name| Named {
                name,
                id: self.album_id.clone(),
            }),
            duration_sec: Some(self.duration_sec).filter(|seconds| *seconds > 0.0),
            explicit: false,
            thumbnail: self.artwork.clone(),
            index: None,
            plays: None,
            removal: None,
            history_token: None,
        }
    }
}

/// Follows the song playing and gives back each session once it is over.
#[derive(Default)]
pub struct Recorder {
    session: Option<Session>,
    /// Where the song was, and when.
    anchor: Option<(i64, f64)>,
}

impl Recorder {
    /// Told what plays, whether it plays, where it is and when (in ms since 1970).
    pub fn hear(
        &mut self,
        track: Option<&Track>,
        playing: bool,
        position: f64,
        now: i64,
    ) -> Option<Session> {
        let same = matches!((&self.session, track), (Some(session), Some(track)) if session.video_id == track.video_id);
        let mut over = None;
        if !same {
            over = self.finish();
        }
        let Some(track) = track.filter(|_| playing) else {
            self.anchor = None;
            return over;
        };
        let session = self.session.get_or_insert_with(|| Session {
            id: format!("{:032x}", fastrand::u128(..)),
            video_id: track.video_id.clone(),
            title: track.title.clone(),
            artist: track.artist_line(),
            artist_id: (track.artists.len() == 1)
                .then(|| track.artists[0].id.clone())
                .flatten(),
            album: track.album.as_ref().map(|album| album.name.clone()),
            album_id: track.album.as_ref().and_then(|album| album.id.clone()),
            artwork: track.thumbnail.clone(),
            duration_sec: track.duration_sec.unwrap_or(0.0),
            started_at: now,
            listened_ms: 0,
            counted: false,
        });
        if let Some((at, was)) = self.anchor {
            session.listened_ms += listened(now.saturating_sub(at).max(0) as u64, was, position);
        }
        self.anchor = Some((now, position));
        session.counted |= session.listened_ms >= play_threshold(session.duration_sec);
        over
    }

    /// The session so far, once something of it was heard: at the end of a song, or when
    /// Ciel closes.
    pub fn finish(&mut self) -> Option<Session> {
        self.anchor = None;
        self.session
            .take()
            .filter(|session| session.listened_ms > 0)
    }
}

pub fn load(file: &Path) -> Vec<Session> {
    let text = fs::read_to_string(file).unwrap_or_default();
    // A line cut short by a crash is passed over, not the whole history.
    text.lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

pub fn add(file: &Path, session: &Session) -> Result<()> {
    add_all(file, std::slice::from_ref(session))
}

/// Adds many sessions with the file opened once, as an import brings thousands.
pub fn add_all(file: &Path, sessions: &[Session]) -> Result<()> {
    if sessions.is_empty() {
        return Ok(());
    }
    let mut line = String::new();
    for session in sessions {
        line.push_str(&serde_json::to_string(session)?);
        line.push('\n');
    }
    // A crash may have left a half line: start a new line, or this record is lost with
    // it.
    let mut opened = OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(file)?;
    let mut last = *b"\n";
    if opened.seek(SeekFrom::End(-1)).is_ok() {
        opened.read_exact(&mut last)?;
    }
    if last[0] != b'\n' {
        line.insert(0, '\n');
    }
    opened.write_all(line.as_bytes())?;
    Ok(())
}

pub fn clear(file: &Path) -> Result<()> {
    match fs::remove_file(file) {
        Err(problem) if problem.kind() != std::io::ErrorKind::NotFound => Err(problem.into()),
        _ => Ok(()),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Period {
    Week,
    Month,
    Year,
    All,
}

impl Period {
    pub fn label(self, now: DateTime<Local>) -> String {
        match self {
            Period::Week => "This week".into(),
            Period::Month => now.format("%B %Y").to_string(),
            Period::Year => now.year().to_string(),
            Period::All => "All time".into(),
        }
    }

    /// When the period began, in milliseconds since 1970.
    pub fn start(self, now: DateTime<Local>) -> i64 {
        let day = now.date_naive();
        let first = match self {
            Period::All => return 0,
            Period::Week => {
                day - chrono::Days::new(u64::from(day.weekday().num_days_from_monday()))
            }
            Period::Month => day.with_day(1).unwrap_or(day),
            Period::Year => day
                .with_day(1)
                .and_then(|day| day.with_month(1))
                .unwrap_or(day),
        };
        let midnight = first.and_time(NaiveTime::MIN);
        Local
            .from_local_datetime(&midnight)
            .earliest()
            .map_or(0, |at| at.timestamp_millis())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub key: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub artwork: Option<String>,
    pub ms: u64,
    pub plays: u32,
    /// The first session of it heard, to play it from.
    pub track: Session,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub total_ms: u64,
    pub plays: u32,
    pub songs: Vec<Row>,
    pub artists: Vec<Row>,
    pub albums: Vec<Row>,
    /// Midnight of the day most was heard, in ms since 1970.
    pub busiest_day: Option<i64>,
    pub busiest_day_ms: u64,
    pub peak_hour: Option<u32>,
}

fn rank<'a>(
    sessions: &[&'a Session],
    key: impl Fn(&Session) -> Option<String>,
    title: impl Fn(&'a Session) -> String,
    subtitle: impl Fn(&'a Session) -> Option<String>,
) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    let mut found: HashMap<String, usize> = HashMap::new();
    for &session in sessions {
        let Some(key) = key(session) else { continue };
        if let Some(&at) = found.get(&key) {
            rows[at].ms += session.listened_ms;
            rows[at].plays += u32::from(session.counted);
            continue;
        }
        found.insert(key.clone(), rows.len());
        rows.push(Row {
            key,
            title: title(session),
            subtitle: subtitle(session),
            artwork: session.artwork.clone(),
            ms: session.listened_ms,
            plays: u32::from(session.counted),
            track: session.clone(),
        });
    }
    rows.sort_by(|a, b| b.ms.cmp(&a.ms).then_with(|| a.title.cmp(&b.title)));
    rows
}

pub fn summarize(sessions: &[Session], period: Period, now: DateTime<Local>) -> Summary {
    let (start, end) = (period.start(now), now.timestamp_millis());
    let mut heard: Vec<&Session> = sessions
        .iter()
        .filter(|s| s.started_at >= start && s.started_at <= end && s.listened_ms > 0)
        .collect();
    heard.sort_by_key(|session| session.started_at);
    let lower = |text: &str| text.trim().to_lowercase();
    let mut days: HashMap<i64, u64> = HashMap::new();
    let mut hours = [0u64; 24];
    for session in &heard {
        let Some(at) = Local.timestamp_millis_opt(session.started_at).single() else {
            continue;
        };
        let midnight = Local
            .from_local_datetime(&at.date_naive().and_time(NaiveTime::MIN))
            .earliest();
        *days
            .entry(midnight.map_or(0, |day| day.timestamp_millis()))
            .or_default() += session.listened_ms;
        hours[at.hour() as usize] += session.listened_ms;
    }
    let busiest = days
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)));
    let peak = (0..24)
        .max_by_key(|&hour| (hours[hour], std::cmp::Reverse(hour)))
        .filter(|&hour| hours[hour] > 0);
    Summary {
        total_ms: heard.iter().map(|s| s.listened_ms).sum(),
        plays: heard.iter().map(|s| u32::from(s.counted)).sum(),
        songs: rank(
            &heard,
            |s| Some(s.video_id.clone()),
            |s| s.title.clone(),
            |s| Some(s.artist.clone()),
        ),
        artists: rank(
            &heard,
            |s| Some(lower(&s.artist)).filter(|a| !a.is_empty()),
            |s| s.artist.clone(),
            |_| None,
        ),
        albums: rank(
            &heard,
            |s| {
                let album = s.album.as_ref()?;
                Some(
                    s.album_id
                        .clone()
                        .unwrap_or_else(|| format!("{}|{}", lower(album), lower(&s.artist))),
                )
            },
            |s| s.album.clone().unwrap_or_default(),
            |s| Some(s.artist.clone()),
        ),
        busiest_day: busiest.map(|day| day.0),
        busiest_day_ms: busiest.map_or(0, |day| day.1),
        peak_hour: peak.map(|hour| hour as u32),
    }
}

/// "42 min", "3 hr 5 min", and past a day back to minutes: "1,500 min".
pub fn listening(ms: u64) -> String {
    let minutes = ms / 60_000;
    match minutes {
        // A song heard for seconds still shows it was heard.
        0 if ms > 0 => "<1 min".into(),
        0..60 => format!("{minutes} min"),
        60..1440 => format!("{} hr {} min", minutes / 60, minutes % 60),
        _ => format!("{} min", thousands(minutes)),
    }
}

pub fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

#[cfg(test)]
mod tests;
