//! Replay: each song heard is recorded on the player's thread, and the page and the story
//! are drawn from what was kept when the page opens.

use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::{Arc, Mutex, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result};
use chrono::{Local, TimeZone};
use ciel_core::{
    model::{Named, Track},
    player::{Source, SourceKind},
    replay::{self, Period, Recorder, Row, Session, Summary, listening, thousands},
};
use slint::{ComponentHandle, ModelRc, VecModel};

use super::{Screen, song, tell};
use crate::{App, Item, Pages, Replay as View, ReplayCards, ReplayRank, Toast, player::Now};

const PAGE: &str = "/replay";
const SHOWN: usize = 20;

/// What was heard, shared by the player's thread and the window.
#[derive(Clone)]
pub struct Replay(Arc<Mutex<Kept>>);

type Counted = Box<dyn Fn(&Session) + Send>;

pub(super) struct Kept {
    file: PathBuf,
    recorder: Recorder,
    pub(super) sessions: Vec<Session>,
    summary: Summary,
    /// Told each play that counts, for ListenBrainz.
    counted: Option<Counted>,
}

impl Replay {
    pub fn open(profile: &std::path::Path) -> Self {
        let file = profile.join("replay.jsonl");
        let sessions = replay::load(&file);
        let kept = Kept {
            file,
            recorder: Recorder::default(),
            sessions,
            summary: Summary::default(),
            counted: None,
        };
        Self(Arc::new(Mutex::new(kept)))
    }

    /// Calls `told` with each play that counts, from the player's thread.
    pub fn on_counted(&self, told: impl Fn(&Session) + Send + 'static) {
        self.kept().counted = Some(Box::new(told));
    }

    pub(super) fn kept(&self) -> std::sync::MutexGuard<'_, Kept> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Told every change of the player.
    pub fn look(&self, now: &Now) {
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_millis() as i64);
        let mut kept = self.kept();
        let over = kept
            .recorder
            .hear(now.track.as_ref(), now.playing, f64::from(now.position), at);
        if let Some(session) = over {
            kept.keep(session);
        }
    }

    /// This month's songs heard, newest first, as 2.x's Radio takes its seeds.
    pub(super) fn this_month(&self) -> Vec<Track> {
        let start = Period::Month.start(Local::now());
        let kept = self.kept();
        let mut heard: Vec<&Session> = kept
            .sessions
            .iter()
            .filter(|s| s.started_at >= start && s.listened_ms > 0)
            .collect();
        heard.sort_by_key(|s| std::cmp::Reverse(s.started_at));
        heard.into_iter().map(track).collect()
    }

    /// Keeps what was heard of the song playing when Ciel closes.
    pub fn finish(&self) {
        let mut kept = self.kept();
        if let Some(session) = kept.recorder.finish() {
            kept.keep(session);
        }
    }
}

impl Kept {
    fn keep(&mut self, session: Session) {
        if let Err(problem) = replay::add(&self.file, &session) {
            eprintln!("replay: {problem:#}");
        }
        if let Some(told) = self.counted.as_ref().filter(|_| session.counted) {
            told(&session);
        }
        self.sessions.push(session);
    }
}

fn period(name: &str) -> Period {
    match name {
        "week" => Period::Week,
        "month" => Period::Month,
        "year" => Period::Year,
        _ => Period::All,
    }
}

fn rank(row: &Row) -> ReplayRank {
    ReplayRank {
        title: row.title.as_str().into(),
        detail: row.subtitle.clone().unwrap_or_default().into(),
        art: row.artwork.clone().unwrap_or_default().into(),
        time: listening(row.ms).into(),
    }
}

fn track(session: &Session) -> Track {
    Track {
        video_id: session.video_id.clone(),
        title: session.title.clone(),
        artists: vec![Named {
            name: session.artist.clone(),
            id: session.artist_id.clone(),
        }],
        album: session.album.clone().map(|name| Named {
            name,
            id: session.album_id.clone(),
        }),
        duration_sec: Some(session.duration_sec).filter(|seconds| *seconds > 0.0),
        explicit: false,
        thumbnail: session.artwork.clone(),
        index: None,
        plays: None,
        removal: None,
        history_token: None,
    }
}

fn hour(hour: u32) -> String {
    match hour {
        0 => "midnight".into(),
        12 => "noon".into(),
        1..12 => format!("{hour} AM"),
        _ => format!("{} PM", hour - 12),
    }
}

/// Draws the page from what was kept, for the period chosen.
fn show(screen: &Screen, app: &App) {
    let view = app.global::<View>();
    let now = Local::now();
    let chosen = period(&view.get_period());
    let mut kept = screen.replay.kept();
    let summary = replay::summarize(&kept.sessions, chosen, now);
    let plays = summary.plays;
    view.set_empty(summary.total_ms == 0);
    view.set_label(chosen.label(now).into());
    view.set_minutes(thousands(summary.total_ms / 60_000).into());
    view.set_plays(
        format!(
            "{} {}",
            thousands(u64::from(plays)),
            if plays == 1 { "play" } else { "plays" }
        )
        .into(),
    );
    let day = summary
        .busiest_day
        .and_then(|day| Local.timestamp_millis_opt(day).single());
    view.set_busiest(
        day.map(|day| day.format("%A, %B %-d").to_string())
            .unwrap_or_default()
            .into(),
    );
    view.set_busiest_time(listening(summary.busiest_day_ms).into());
    view.set_peak(summary.peak_hour.map(hour).unwrap_or_default().into());
    let songs: Vec<Item> = summary
        .songs
        .iter()
        .take(SHOWN)
        .map(|row| Item {
            duration: listening(row.ms).into(),
            ..song(&track(&row.track))
        })
        .collect();
    view.set_songs(ModelRc::new(VecModel::from(songs)));
    let ranks = |rows: &[Row]| {
        ModelRc::new(VecModel::from(
            rows.iter().take(SHOWN).map(rank).collect::<Vec<_>>(),
        ))
    };
    view.set_artists(ranks(&summary.artists));
    view.set_albums(ranks(&summary.albums));
    kept.summary = summary;
}

/// Plays these of the songs heard, most heard first.
fn play(screen: &Screen, title: &str, sessions: Vec<&Session>, at: usize) {
    let tracks: Vec<Track> = sessions.into_iter().map(track).collect();
    screen.songs.know(tracks.clone());
    let source = Source {
        title: title.into(),
        kind: SourceKind::Other,
        id: None,
    };
    screen
        .player
        .edit(move |queue, _| queue.play_list(tracks, at, &source));
}

/// Saves the card at this place in the window in Pictures › Ciel, and shows it there.
fn share(app: &App, x: f32, y: f32, width: f32, height: f32, label: &str) -> Result<PathBuf> {
    let shot = app.window().take_snapshot()?;
    let scale = app.window().scale_factor();
    let (full_w, full_h) = (shot.width(), shot.height());
    let picture = image::RgbaImage::from_raw(full_w, full_h, shot.as_bytes().to_vec())
        .context("the window's picture")?;
    let px = |at: f32, most: u32| ((at * scale).round().max(0.0) as u32).min(most);
    let (left, top) = (px(x, full_w), px(y, full_h));
    let (w, h) = (px(width, full_w - left), px(height, full_h - top));
    let card = image::imageops::crop_imm(&picture, left, top, w, h).to_image();
    let folder = dirs::picture_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("Ciel");
    fs::create_dir_all(&folder)?;
    let file = folder.join(format!("Ciel Replay – {label}.png"));
    card.save(&file)?;
    let _ = Command::new("explorer")
        .arg(format!("/select,{}", file.display()))
        .spawn();
    Ok(file)
}

pub fn join(app: &App, screen: &Screen) {
    let view = app.global::<View>();
    let on = screen.clone();
    view.on_set_period(move |name| {
        let app = on.window.unwrap();
        app.global::<View>().set_period(name);
        show(&on, &app);
    });

    let on = screen.clone();
    view.on_play(move |at| {
        let kept = on.replay.kept();
        let sessions = kept
            .summary
            .songs
            .iter()
            .take(SHOWN)
            .map(|row| &row.track)
            .collect();
        play(&on, "Replay", sessions, at as usize);
    });

    let pick = |artists: bool| {
        let on = screen.clone();
        move |at: i32| {
            let kept = on.replay.kept();
            let rows = if artists {
                &kept.summary.artists
            } else {
                &kept.summary.albums
            };
            let Some(row) = rows.get(at as usize) else {
                return;
            };
            let lower = |text: &str| text.trim().to_lowercase();
            let sessions = kept
                .summary
                .songs
                .iter()
                .map(|song| &song.track)
                .filter(|song| {
                    if artists {
                        lower(&song.artist) == row.key
                    } else {
                        song.album_id.as_ref().map_or(
                            song.album == row.track.album && song.artist == row.track.artist,
                            |id| *id == row.key,
                        )
                    }
                });
            play(&on, &row.title, sessions.collect(), 0);
        }
    };
    view.on_play_artist(pick(true));
    view.on_play_album(pick(false));

    let on = screen.clone();
    view.on_clear(move || {
        let app = on.window.unwrap();
        let mut kept = on.replay.kept();
        if let Err(problem) = replay::clear(&kept.file) {
            return tell(&app, Err(problem));
        }
        kept.sessions.clear();
        kept.recorder = Recorder::default();
        drop(kept);
        show(&on, &app);
    });

    let on = screen.clone();
    app.global::<ReplayCards>().on_open(move |story| {
        let app = on.window.unwrap();
        app.global::<View>().set_period("all".into());
        app.global::<Pages>().invoke_open(PAGE.into());
        app.global::<View>().set_story(story);
    });

    let window = app.as_weak();
    view.on_share(move |x, y, width, height| {
        let app = window.unwrap();
        let label = app.global::<View>().get_label();
        match share(&app, x, y, width, height, &label) {
            Ok(_) => app
                .global::<Toast>()
                .invoke_say("Saved in Pictures › Ciel.".into()),
            Err(problem) => tell(&app, Err(problem)),
        }
    });
}

/// Draws the page each time it opens, with what was heard since.
pub(super) fn arrive(screen: &Screen, page: &str) {
    if page == "/library" {
        super::replay_cards::cards(screen, &screen.window.unwrap());
    }
    if page == PAGE {
        show(screen, &screen.window.unwrap());
    } else {
        // The story belongs to the page.
        screen.window.unwrap().global::<View>().set_story(-1);
    }
}
