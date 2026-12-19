//! Plays real songs, silently. Not part of the usual checks, since it needs the internet
//! and speakers: `cargo test -p ciel-app -- --ignored --nocapture`

use std::{
    sync::{Arc, Mutex},
    time::Instant,
};

use ciel_core::{
    player::{Source, SourceKind},
    store::{Library, Store},
};

use super::*;

struct Listening {
    player: Player,
    now: Arc<Mutex<Now>>,
}

impl Listening {
    fn now(&self) -> Now {
        self.now.lock().unwrap().clone()
    }

    /// Waits for something to happen, and says how long it took.
    #[track_caller]
    fn until(&self, what: &str, happened: impl Fn(&Now) -> bool) -> Now {
        let start = Instant::now();
        while !happened(&self.now()) {
            let now = self.now();
            assert!(start.elapsed().as_secs() < 30, "never {what}: {now:?}");
            thread::sleep(Duration::from_millis(10));
        }
        println!("{what}: {:.1} s", start.elapsed().as_secs_f64());
        self.now()
    }
}

fn open(folder: &std::path::Path) -> (Online, Listening) {
    let library = Library::open(folder, Some(folder.join("Music"))).unwrap();
    let store = Store::open(folder, &library).unwrap();
    let online = Online::new(folder, store);
    let now: Arc<Mutex<Now>> = Arc::default();
    let seen = now.clone();
    let player = Player::start(online.clone(), move |shown| {
        if let Shown::Now(now) = shown {
            *seen.lock().unwrap() = *now;
        }
    })
    .unwrap();
    player.set_volume(0.0);
    (online, Listening { player, now })
}

#[test]
#[ignore = "needs the internet and speakers"]
fn a_real_queue_plays_seeks_skips_fades_and_resumes() {
    let folder = std::env::temp_dir().join(format!("ciel-player-{}", std::process::id()));
    let (online, listening) = open(&folder);
    let player = &listening.player;
    let songs = online.youtube().unwrap().search_songs("daft punk").unwrap();
    let id = |at: usize| songs[at].video_id.clone();
    let heard = |at: usize| {
        let id = id(at);
        move |now: &Now| {
            let playing = now.track.as_ref().is_some_and(|t| t.video_id == id);
            playing && !now.loading && now.position >= 1
        }
    };
    let source = Source {
        title: "Test".into(),
        kind: SourceKind::Search,
        id: None,
    };
    let list = songs[..4].to_vec();
    player.edit(move |queue, _| queue.play_list(list, 0, &source));
    let now = listening.until("first song", heard(0));
    assert!(now.playing && now.problem.is_none());

    let middle = now.duration / 2;
    player.seek(middle.into());
    listening.until("jumped ahead", |now| now.position > middle);
    player.seek(20.0);
    listening.until("jumped back", |now| (21..30).contains(&now.position));

    player.play_pause();
    let paused = listening.until("paused", |now| !now.playing);
    thread::sleep(Duration::from_millis(1500));
    assert!(listening.now().position <= paused.position + 1);
    player.play_pause();

    player.edit(|queue, _| queue.next(false));
    let second = listening.until("second song", heard(1));

    // By itself, with a fade, into the third.
    player.set_crossfade(3.0);
    player.seek(f64::from(second.duration) - 8.0);
    let third = listening.until("faded into the third", heard(2));
    player.set_crossfade(0.0);
    player.seek(f64::from(third.duration) - 4.0);
    listening.until("went on to the fourth", heard(3));

    // Quickly, as impatient people do.
    for _ in 0..3 {
        player.edit(|queue, _| queue.back(0.0));
    }
    listening.until("back to the first", heard(0));
    player.seek(60.0);
    listening.until("at a minute", |now| now.position >= 61);

    drop(listening);
    let (_online, again) = open(&folder);
    let now = again.until("left off there", |now| now.track.is_some());
    assert_eq!(now.track.unwrap().video_id, id(0));
    assert!(!now.playing && (60..70).contains(&now.position));
    again.player.play_pause();
    again.until("and plays on", |now| now.playing && now.position > 65);
    drop(again);
    std::fs::remove_dir_all(folder).unwrap();
}
