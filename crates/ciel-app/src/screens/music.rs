//! The player bar, the Up Next panel and every way to start a song.

use std::{
    sync::{Arc, Mutex, PoisonError},
    thread,
};

use anyhow::Result;
use ciel_core::{
    model::{Link, Track},
    player::{Entry, Move, Queue, Repeat, Source, SourceKind, Tier},
    youtube,
};
use slint::{ComponentHandle, SharedString};

use super::{
    Screen, Songs,
    discord::Profile,
    follow, list, pages, song,
    stations::{self, Station},
    tell, version,
};
use crate::{
    App, Music, Now as Shows, Outside, QueueRow, Toast,
    online::Online,
    player::{Now, Player, Shown, SleepFor, countdown, local::is_youtube, sleep_length},
};

pub fn start(
    app: &App,
    online: &Online,
    songs: &Songs,
    profile: &Profile,
    replay: &super::replay::Replay,
    party: &super::party::Party,
    connect: &Arc<std::sync::OnceLock<super::connect::Session>>,
) -> Result<Player> {
    let (window, asks, songs) = (app.as_weak(), online.clone(), songs.clone());
    let before = Arc::new(Mutex::new(Now::default()));
    let (profile, replay, party) = (profile.clone(), replay.clone(), party.clone());
    let connect = connect.clone();
    Player::start(online.clone(), move |shown| {
        party.look(&shown);
        if let Some(connect) = connect.get() {
            connect.look(&shown);
        }
        if let Shown::Now(now) = &shown {
            profile.look(now);
            replay.look(now);
            super::scrobbling::look(now);
        }
        let (songs, before, online) = (songs.clone(), before.clone(), asks.clone());
        let _ = window.upgrade_in_event_loop(move |app| {
            match shown {
                Shown::Now(now) => {
                    let mut before = before.lock().unwrap_or_else(PoisonError::into_inner);
                    songs.know(now.track.clone());
                    show_now(&app, &online, &before, &now);
                    *before = *now;
                }
                Shown::Queue(entries, at) => {
                    songs.know(entries.iter().map(|entry| entry.track.clone()));
                    show_queue(&app, &entries, at);
                }
            }
            follow(&app);
        });
    })
}

fn show_now(app: &App, online: &Online, before: &Now, now: &Now) {
    let music = app.global::<Music>();
    music.set_now(Shows {
        item: now.track.as_ref().map(song).unwrap_or_default(),
        playing: now.playing,
        loading: now.loading,
        position: now.position as i32,
        duration: now.duration as i32,
        volume: now.volume as f32,
        muted: now.muted,
        shuffle: now.shuffle,
        repeat: format!("{:?}", now.repeat).to_lowercase().into(),
        autoplay: now.autoplay,
        crossfade: now.crossfade as i32,
        automix: now.automix,
        automix_bars: now.automix_bars as i32,
        mixing: now.mixing,
        karaoke: now.karaoke,
        karaoke_level: now.karaoke_level as f32,
        karaoke_status: now.karaoke_status.into(),
        sleep: match (now.sleep_left, now.sleep_after_song) {
            (Some(left), _) => format!("{} left", countdown(left)),
            (None, true) => "after this song".into(),
            (None, false) => String::new(),
        }
        .into(),
        sleep_fade: now.sleep_fade_out,
        sleep_minutes: now.sleep_minutes as i32,
        sleep_custom: sleep_length(now.sleep_minutes).into(),
        mix_from: now.mix_window.map_or(0.0, |w| w.0 as f32),
        mix_to: now.mix_window.map_or(0.0, |w| w.1 as f32),
        problem: now.problem.clone().unwrap_or_default().into(),
        quality: super::pipeline::quality(&now.stream, now.mixing).into(),
        stream: match (now.stream.as_str(), &now.mix_style) {
            ("", _) => "Measuring the stream…".into(),
            (stream, Some(style)) if now.automix => format!("{stream} · Automix: {style}").into(),
            (stream, _) => stream.into(),
        },
    });
    super::announce::heard(app, online, now);
    let id = |now: &Now| now.track.as_ref().map(|track| track.video_id.clone());
    if id(before) != id(now) {
        music.set_liked(false);
        if let Some(id) = id(now) {
            if is_youtube(&id) {
                show_liked(app, online, id.clone());
            }
            version::show(app, online, id);
        }
    }
    if let (Some(problem), Some(id)) = (&now.problem, id(now))
        && before.problem != now.problem
    {
        let toast = app.global::<Toast>();
        if is_youtube(&id) {
            toast.invoke_offer(problem.into(), youtube::web_address(&id).into());
        } else {
            toast.invoke_say(problem.into());
        }
    }
}

/// Fills in the star, unless another song has started by the time YouTube answers.
fn show_liked(app: &App, online: &Online, id: String) {
    let (window, online) = (app.as_weak(), online.clone());
    thread::spawn(move || {
        let youtube = online.youtube().ok().filter(|y| y.is_signed_in());
        let Some(Ok(Some(true))) = youtube.map(|youtube| youtube.like(&id)) else {
            return;
        };
        let _ = window.upgrade_in_event_loop(move |app| {
            let music = app.global::<Music>();
            if music.get_now().item.id == id {
                music.set_liked(true);
            }
        });
    });
}

fn show_queue(app: &App, entries: &[Entry], at: usize) {
    let music = app.global::<Music>();
    music.set_queue(list(rows(entries, at)));
    let source = entries.get(at).and_then(|entry| entry.source.as_ref());
    music.set_playing_from(source.map_or("", |source| &source.title).into());
    let radio = source.is_some_and(|source| source.kind == SourceKind::Radio);
    app.global::<Outside>().set_radio(radio);
    let mut upcoming = entries.iter().skip(at + 1);
    music.set_can_clear(upcoming.any(|entry| entry.tier == Tier::User));
}

/// What is still to come, with a heading where AutoPlay's own songs begin.
fn rows(entries: &[Entry], at: usize) -> Vec<QueueRow> {
    let mut rows = Vec::new();
    let mut headed = false;
    for (place, entry) in entries.iter().enumerate().skip(at + 1) {
        if entry.tier == Tier::Autoplay && !headed {
            headed = true;
            rows.push(QueueRow {
                heading: true,
                place: -1,
                ..QueueRow::default()
            });
        }
        rows.push(QueueRow {
            item: song(&entry.track),
            place: place as i32,
            heading: false,
        });
    }
    rows
}

/// A change to the queue that keeps the song playing.
fn stay(
    change: impl FnOnce(&mut Queue) + Send + 'static,
) -> impl FnOnce(&mut Queue, f64) -> Move + Send + 'static {
    move |queue, _| {
        change(queue);
        Move::Stay
    }
}

pub fn join(app: &App, screen: &Screen) {
    let music = app.global::<Music>();
    /// Gives a button its own handle to the player.
    macro_rules! on {
        ($button:ident, |$player:ident $(, $value:ident)*| $does:expr) => {
            let $player = screen.player.clone();
            music.$button(move |$($value),*| $does);
        };
    }
    on!(on_play_pause, |player| player.play_pause());
    on!(on_next, |player| player.edit(|queue, _| queue.next(false)));
    on!(on_back, |player| player.edit(|queue, at| queue.back(at)));
    on!(on_seek, |player, to| player.seek(to.into()));
    on!(on_set_volume, |player, to| player.set_volume(to.into()));
    on!(on_mute, |player| player.mute());
    on!(on_set_automix, |player, on| player.set_automix(on));
    on!(on_set_automix_bars, |player, bars| player
        .set_automix_bars(bars.into()));
    on!(on_set_karaoke, |player, on| player.set_karaoke(on));
    on!(on_set_sleep, |player, minutes| player.set_sleep(
        match minutes {
            -1 => SleepFor::AfterSong,
            0 => SleepFor::Off,
            m => SleepFor::Minutes(m.unsigned_abs()),
        }
    ));
    on!(on_set_sleep_fade, |player, on| player
        .set_sleep_fade_out(on));
    on!(on_set_sleep_minutes, |player, m| player
        .set_sleep_minutes(m.unsigned_abs()));
    on!(on_set_karaoke_level, |player, level| player
        .set_karaoke_level(level.into()));
    on!(on_set_crossfade, |player, to| player
        .set_crossfade(to.into()));
    on!(on_shuffle, |player| player
        .edit(stay(|queue| queue.toggle_shuffle())));
    on!(on_repeat, |player| player.edit(stay(|queue| {
        queue.set_repeat(match queue.repeat() {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        });
    })));
    on!(on_autoplay, |player| player.edit(stay(
        |queue| queue.set_autoplay(!queue.has_autoplay())
    )));

    on!(on_jump, |player, row| player
        .edit(move |queue, _| queue.jump(row as usize)));
    on!(on_remove, |player, row| player
        .edit(stay(move |queue| queue.remove(row as usize))));
    on!(on_move, |player, from, to| player.edit(stay(
        move |queue| queue.reorder(from as usize, to as usize)
    )));
    on!(on_clear, |player| player.edit(stay(|queue| queue.clear())));
    on!(on_play_next_again, |player, row| player.edit(
        move |queue, _| {
            let Some(entry) = queue.entries().get(row as usize).cloned() else {
                return Move::Stay;
            };
            queue.remove(row as usize);
            queue.add(vec![entry.track], entry.source.as_ref(), true)
        }
    ));

    songs(&music, screen);
    like(&music, screen);
}

fn songs(music: &Music<'_>, screen: &Screen) {
    let (player, known) = (screen.player.clone(), screen.songs.clone());
    music.on_play(move |id| {
        let Some(track) = known.get(&id) else { return };
        let source = Source {
            title: track.title.clone(),
            kind: SourceKind::Other,
            id: None,
        };
        player.edit(move |queue, _| queue.play_one(track, &source));
    });

    let on = screen.clone();
    music.on_play_video(move |page| {
        let (id, screen) = (page.trim_start_matches("/watch?v=").to_owned(), on.clone());
        on.ask(
            move |youtube| youtube.links(&id),
            move |app, track| match track {
                Ok(track) => {
                    let source = Source {
                        title: track.title.clone(),
                        kind: SourceKind::Other,
                        id: None,
                    };
                    screen.songs.know([track.clone()]);
                    screen
                        .player
                        .edit(move |queue, _| queue.play_one(track, &source));
                }
                Err(problem) => tell(app, Err(problem)),
            },
        );
    });

    let on = screen.clone();
    music.on_start_radio(move |id| {
        if let Some(track) = on.songs.get(&id) {
            on.player.start_radio(track.clone());
            stations::remember(&on, Station::song(track));
        }
    });

    let add = |next: bool| {
        let (player, known) = (screen.player.clone(), screen.songs.clone());
        move |id: SharedString| {
            let tracks: Vec<Track> = known.get(&id).into_iter().collect();
            player.edit(move |queue, _| queue.add(tracks, None, next));
        }
    };
    music.on_play_next(add(true));
    music.on_add(add(false));

    let (on, known) = (screen.clone(), screen.songs.clone());
    music.on_open_song_page(move |id, kind| {
        let Some(track) = known.get(&id) else { return };
        on.ask(
            move |youtube| {
                // A song from a list may not name its album or artist page; a search for it does.
                let pages = |track: &Track| {
                    let album = track.album.as_ref().and_then(|album| album.id.clone());
                    let artist = track.artists.iter().find_map(|artist| artist.id.clone());
                    if kind == "album" { album } else { artist }
                };
                if let Some(page) = pages(&track) {
                    return anyhow::Ok(page);
                }
                let words = format!("{} {}", track.title, track.artist_line());
                let found = youtube.search_songs(&words)?;
                found
                    .iter()
                    .find(|other| other.video_id == track.video_id)
                    .or(found.first())
                    .and_then(pages)
                    .ok_or_else(|| anyhow::anyhow!("Couldn’t open that page"))
            },
            |app, page| match page {
                Ok(page) => app.global::<crate::Pages>().invoke_open(
                    pages::page(&Link {
                        browse_id: page,
                        params: None,
                    })
                    .into(),
                ),
                Err(problem) => tell(app, Err(problem)),
            },
        );
    });
}

fn like(music: &Music<'_>, screen: &Screen) {
    let screen = screen.clone();
    music.on_like(move || {
        let app = screen.window.unwrap();
        let music = app.global::<Music>();
        let (id, liked) = (music.get_now().item.id, !music.get_liked());
        // Shown at once, and taken back if YouTube says no.
        music.set_liked(liked);
        super::connect::tell_liked(&screen.connect, &id, liked);
        let song = music.get_now().item;
        super::scrobbling::love(song.detail.into(), song.title.into(), liked);
        let rated = id.clone();
        screen.ask(
            move |youtube| youtube.set_like(&rated, liked.then_some(true)),
            move |app, done| {
                let music = app.global::<Music>();
                if done.is_err() && music.get_now().item.id == id {
                    music.set_liked(!liked);
                }
                tell(app, done);
            },
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heads_autoplays_songs_once() {
        let entry = |tier| Entry::new(Track::default(), tier, None);
        let tiers = [
            Tier::Context,
            Tier::User,
            Tier::Context,
            Tier::Autoplay,
            Tier::Autoplay,
        ];
        let entries: Vec<_> = tiers.into_iter().map(entry).collect();
        let shown = |at| -> Vec<i32> { rows(&entries, at).iter().map(|row| row.place).collect() };
        assert_eq!(shown(0), [1, 2, -1, 3, 4]);
        assert_eq!(shown(3), [-1, 4]);
        assert!(shown(4).is_empty());
    }
}
