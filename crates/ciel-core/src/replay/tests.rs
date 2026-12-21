use chrono::{Local, TimeZone};

use super::*;
use crate::model::{Named, Track};

fn track(id: &str, artist: &str, album: Option<&str>, duration: f64) -> Track {
    Track {
        video_id: id.into(),
        title: format!("Song {id}"),
        artists: vec![Named {
            name: artist.into(),
            id: None,
        }],
        album: album.map(|name| Named {
            name: name.into(),
            id: None,
        }),
        duration_sec: Some(duration),
        explicit: false,
        thumbnail: None,
        index: None,
        plays: None,
        removal: None,
        history_token: None,
    }
}

#[test]
fn only_time_the_song_moves_on_for_counts() {
    assert_eq!(listened(1000, 10.0, 11.0), 1000);
    // A seek forward, a seek back, a stall.
    assert_eq!(listened(1000, 10.0, 60.0), 0);
    assert_eq!(listened(1000, 60.0, 10.0), 0);
    assert_eq!(listened(1000, 10.0, 10.0), 0);
    assert_eq!(listened(20_000, 0.0, 20.0), 8000);
    assert_eq!(
        (
            play_threshold(0.0),
            play_threshold(200.0),
            play_threshold(900.0)
        ),
        (30_000, 100_000, 240_000)
    );
}

#[test]
fn a_session_runs_from_one_song_to_the_next_through_pauses() {
    let (a, b) = (track("a", "X", None, 60.0), track("b", "X", None, 60.0));
    let mut recorder = Recorder::default();
    let mut ended = Vec::new();
    for second in 0..=40 {
        ended.extend(recorder.hear(Some(&a), true, f64::from(second), i64::from(second) * 1000));
    }
    // Paused for a minute: nothing heard, nothing over.
    ended.extend(recorder.hear(Some(&a), false, 40.0, 41_000));
    ended.extend(recorder.hear(Some(&a), true, 40.0, 101_000));
    ended.extend(recorder.hear(Some(&a), true, 41.0, 102_000));
    assert!(ended.is_empty());
    ended.extend(recorder.hear(Some(&b), true, 0.0, 103_000));
    let session = &ended[0];
    assert_eq!(
        (
            session.video_id.as_str(),
            session.listened_ms,
            session.counted
        ),
        ("a", 41_000, true)
    );
    assert_eq!(
        recorder.hear(None, false, 0.0, 104_000),
        None,
        "nothing of b was heard yet"
    );
}

#[test]
fn sessions_are_kept_one_a_line_and_a_broken_line_is_passed_over() {
    let file = std::env::temp_dir().join(format!("ciel-replay-{}.jsonl", fastrand::u64(..)));
    let mut recorder = Recorder::default();
    recorder.hear(Some(&track("a", "X", None, 60.0)), true, 0.0, 0);
    recorder.hear(Some(&track("a", "X", None, 60.0)), true, 1.0, 1000);
    let session = recorder.finish().unwrap();
    add(&file, &session).unwrap();
    fs::OpenOptions::new()
        .append(true)
        .open(&file)
        .unwrap()
        .write_all(b"{\"id\":")
        .unwrap();
    add(&file, &session).unwrap();
    assert_eq!(load(&file), vec![session.clone(), session.clone()]);
    clear(&file).unwrap();
    assert!(load(&file).is_empty());
    clear(&file).unwrap();

    // An import's thousands go in at once, after a line cut short too.
    fs::write(&file, b"{\"id\":").unwrap();
    let many = vec![session.clone(); 3];
    add_all(&file, &many).unwrap();
    add_all(&file, &[]).unwrap();
    assert_eq!(load(&file), many);
    clear(&file).unwrap();
}

fn heard(id: &str, artist: &str, album: Option<&str>, at: i64, ms: u64) -> Session {
    let mut session = Recorder::default();
    session.hear(Some(&track(id, artist, album, 200.0)), true, 0.0, at);
    let mut session = session.session.take().unwrap();
    (session.listened_ms, session.counted) = (ms, ms >= play_threshold(200.0));
    session
}

#[test]
fn a_summary_ranks_songs_artists_and_albums_by_time() {
    let now = Local.with_ymd_and_hms(2026, 12, 20, 18, 0, 0).unwrap();
    let at = |day, hour| {
        Local
            .with_ymd_and_hms(2026, 12, day, hour, 0, 0)
            .unwrap()
            .timestamp_millis()
    };
    let sessions = vec![
        heard("a", "Ado", Some("Kyougen"), at(20, 9), 120_000),
        heard("b", "ado ", Some("Kyougen"), at(20, 9), 60_000),
        heard("a", "Ado", Some("Kyougen"), at(19, 21), 200_000),
        heard("c", "Eve", None, at(1, 21), 90_000),
        // Last year, and a song not heard at all.
        heard("d", "Eve", None, at(1, 9) - 400 * 86_400_000, 50_000),
        heard("e", "Eve", None, at(20, 9), 0),
    ];
    let week = summarize(&sessions, Period::Week, now);
    assert_eq!((week.total_ms, week.plays), (380_000, 2));
    assert_eq!(
        week.songs
            .iter()
            .map(|row| (row.key.as_str(), row.ms))
            .collect::<Vec<_>>(),
        [("a", 320_000), ("b", 60_000)]
    );
    assert_eq!(
        (week.artists.len(), week.artists[0].title.as_str()),
        (1, "Ado")
    );
    assert_eq!(week.albums[0].subtitle.as_deref(), Some("Ado"));
    assert_eq!(week.busiest_day, Some(at(19, 0)));
    assert_eq!(week.peak_hour, Some(21));
    let month = summarize(&sessions, Period::Month, now);
    assert_eq!(
        (month.total_ms, month.artists[1].title.as_str()),
        (470_000, "Eve")
    );
    assert_eq!(summarize(&sessions, Period::All, now).total_ms, 520_000);
    assert_eq!(summarize(&[], Period::Year, now), Summary::default());
    assert_eq!(
        (Period::Month.label(now), Period::Year.label(now)),
        ("December 2026".into(), "2026".into())
    );
}

#[test]
fn listening_time_reads_as_in_two_point_x() {
    assert_eq!(listening(59_999), "<1 min");
    assert_eq!(listening(0), "0 min");
    assert_eq!(listening(185 * 60_000), "3 hr 5 min");
    assert_eq!(listening(1500 * 60_000), "1,500 min");
    assert_eq!(thousands(1_234_567), "1,234,567");
}
