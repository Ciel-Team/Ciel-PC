//! The queue as a listener uses it.

use ciel_core::{
    model::{Candidate, Radio, Track},
    player::{Move, Queue, Repeat, Resume, Source, SourceKind},
    store::{JsonFile, Layout},
};

fn tracks(ids: &str) -> Vec<Track> {
    let track = |id: &str| Track {
        video_id: id.into(),
        title: format!("Song {id}"),
        ..Default::default()
    };
    ids.split(' ').map(track).collect()
}

fn album() -> Source {
    Source {
        title: "Album".into(),
        kind: SourceKind::Album,
        id: None,
    }
}

fn radio(ids: &str) -> Radio {
    let song = |track| Candidate {
        track,
        is_video: false,
    };
    Radio {
        candidates: tracks(ids).into_iter().map(song).collect(),
        seed_is_video: false,
    }
}

fn playing(ids: &str, at: usize) -> Queue {
    let mut queue = Queue::new(false, Repeat::Off, true);
    assert_eq!(queue.play_list(tracks(ids), at, &album()), Move::Load);
    queue
}

fn shown(queue: &Queue) -> String {
    let show = |(at, entry): (usize, &ciel_core::player::Entry)| {
        let id = &entry.track.video_id;
        match at == queue.at() {
            true => format!("[{id}]"),
            false => id.clone(),
        }
    };
    let all: Vec<String> = queue.entries().iter().enumerate().map(show).collect();
    all.join(" ")
}

#[test]
fn songs_queued_by_hand_play_once_and_leave() {
    let mut queue = playing("a b c", 0);
    queue.add(tracks("x"), None, false);
    queue.add(tracks("y"), None, true);
    assert_eq!(shown(&queue), "[a] y x b c");
    for expected in ["a [y] x b c", "a y [x] b c", "a [b] c"] {
        assert_eq!(queue.next(true), Move::Load);
        queue.started();
        assert_eq!(shown(&queue), expected);
    }
    queue.add(tracks("z"), None, true);
    queue.clear();
    assert_eq!(shown(&queue), "a [b] c");
}

#[test]
fn adding_to_an_empty_queue_plays() {
    let mut queue = Queue::default();
    assert_eq!(queue.next(false), Move::Stay);
    assert_eq!(queue.add(tracks("a b"), None, false), Move::Load);
    assert_eq!(shown(&queue), "[a] b");
}

#[test]
fn repeat_goes_round_or_stays() {
    let mut queue = playing("a b", 1);
    assert_eq!(queue.next(true), Move::Stay);
    queue.set_repeat(Repeat::All);
    assert_eq!(queue.upcoming().unwrap().video_id, "a");
    assert_eq!(queue.next(true), Move::Load);
    assert_eq!(shown(&queue), "[a] b");
    assert_eq!(queue.back(0.0), Move::Load);
    assert_eq!(shown(&queue), "a [b]");
    queue.set_repeat(Repeat::One);
    assert_eq!(queue.next(true), Move::Restart);
    // The button moves on even so.
    assert_eq!(queue.next(false), Move::Load);
    assert_eq!(shown(&queue), "[a] b");
}

#[test]
fn back_restarts_a_song_well_under_way() {
    let mut queue = playing("a b", 1);
    assert_eq!(queue.back(10.5), Move::Restart);
    assert_eq!(queue.back(9.0), Move::Load);
    assert_eq!(queue.back(0.0), Move::Restart);
    assert_eq!(shown(&queue), "[a] b");
}

#[test]
fn turning_shuffle_off_restores_the_order() {
    let mut queue = playing("a b c d e f", 1);
    queue.add(tracks("x"), None, false);
    queue.toggle_shuffle();
    assert!(shown(&queue).starts_with("a [b] x "));
    assert_ne!(shown(&queue), "a [b] x c d e f");
    queue.toggle_shuffle();
    assert_eq!(shown(&queue), "a [b] x c d e f");

    let mut queue = Queue::new(true, Repeat::Off, true);
    queue.play_list(tracks("a b c d"), 2, &album());
    assert!(shown(&queue).starts_with("[c] "));
    queue.toggle_shuffle();
    assert_eq!(shown(&queue), "[c] a b d");
}

#[test]
fn removing_and_moving() {
    let mut queue = playing("a b c d", 1);
    queue.remove(1);
    queue.remove(0);
    assert_eq!(shown(&queue), "[b] c d");
    queue.reorder(1, 2);
    queue.reorder(0, 1);
    assert_eq!(shown(&queue), "[b] d c");
}

#[test]
fn autoplay_fills_up_and_leaves_when_turned_off() {
    let mut queue = playing("a", 0);
    let wanted = queue.wants_radio(false).unwrap();
    assert!(queue.wants_radio(false).is_none(), "asked twice");
    queue.add_autoplay(&wanted, &radio("a r s"));
    assert_eq!(shown(&queue), "[a] r s");
    queue.set_autoplay(false);
    assert_eq!(shown(&queue), "[a]");
    assert!(queue.wants_radio(true).is_none());
}

#[test]
fn autoplay_ignores_an_answer_for_a_song_already_left() {
    let mut queue = playing("a b", 0);
    let wanted = queue.wants_radio(false).unwrap();
    queue.next(false);
    queue.add_autoplay(&wanted, &radio("r"));
    assert_eq!(shown(&queue), "a [b]");
    assert_eq!(queue.wants_radio(false).unwrap().seed.video_id, "b");
}

#[test]
fn autoplay_turns_to_an_earlier_song_when_a_radio_has_nothing_new() {
    let mut queue = playing("a b", 1);
    let wanted = queue.wants_radio(false).unwrap();
    queue.add_autoplay(&wanted, &radio("b"));
    assert!(queue.wants_radio(false).is_none());
    assert_eq!(queue.wants_radio(true).unwrap().seed.video_id, "a");
}

#[test]
fn a_radio_can_be_stopped_again() {
    let mut queue = playing("a b c", 0);
    assert_eq!(queue.start_radio(tracks("b").remove(0)), Move::Load);
    queue.fill_radio(&tracks("b")[0], &radio("b r s"));
    assert_eq!(shown(&queue), "[b] r s");
    queue.stop_radio();
    assert_eq!(shown(&queue), "a [b] c");

    queue.start_radio(tracks("b").remove(0));
    queue.fill_radio(&tracks("b")[0], &radio("r"));
    queue.next(false);
    queue.stop_radio();
    assert_eq!(shown(&queue), "[r] c");
}

#[test]
fn reads_and_writes_the_place_2x_saved() {
    let saved = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/profile-2.0.5/CielLibrary/config/playback.json"
    );
    let folder = std::env::temp_dir().join(format!("ciel-resume-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("playback.json");
    std::fs::copy(saved, &path).unwrap();
    let open = || JsonFile::open(path.clone(), Layout::Pretty).unwrap();

    let mut file = open();
    let before = Resume::read(&file).unwrap();
    assert!(before.position_sec > 0.0 && !before.track.title.is_empty());
    let next = Resume {
        track: tracks("a").remove(0),
        position_sec: 12.5,
        ..Default::default()
    };
    next.write(&mut file);
    file.save().unwrap();
    let after = Resume::read(&open()).unwrap();
    assert_eq!(
        (after.track.video_id.as_str(), after.position_sec),
        ("a", 12.5)
    );
    assert_eq!(after.recent_video_ids[0], before.track.video_id);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn shuffle_button_turns_shuffle_on_and_keeps_every_song() {
    let mut queue = Queue::new(false, Repeat::Off, true);
    assert_eq!(queue.shuffle_list(tracks("a b c d"), &album()), Move::Load);
    assert!(queue.is_shuffled());
    let mut ids: Vec<&str> = queue
        .entries()
        .iter()
        .map(|e| e.track.video_id.as_str())
        .collect();
    ids.sort_unstable();
    assert_eq!(ids, ["a", "b", "c", "d"]);
    assert_eq!(queue.at(), 0);
}

#[test]
fn a_station_fills_up_only_while_it_plays() {
    let source = album();
    let mut queue = Queue::new(false, Repeat::Off, true);
    queue.play_list(tracks("a"), 0, &source);
    for id in ["b", "a", "c"] {
        assert!(queue.follow(tracks(id).remove(0), &source));
    }
    assert_eq!(queue.entries().len(), 3);
    let other = Source {
        id: Some("other".into()),
        ..album()
    };
    assert!(!queue.follow(tracks("d").remove(0), &other));
    assert_eq!(queue.entries().len(), 3);
}
