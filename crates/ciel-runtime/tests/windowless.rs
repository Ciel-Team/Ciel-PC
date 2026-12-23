//! The runtime without a window: files play, can be controlled and resume after a
//! restart. Needs a sound device, so run by hand: `cargo test -p ciel-runtime --test
//! windowless -- --ignored`

use std::{
    fs,
    path::Path,
    thread,
    time::{Duration, Instant},
};

use ciel_runtime::{Runtime, Snapshot};

/// Ten seconds of silence as a WAV: mono, 8 kHz, 16 bits.
fn silence(file: &Path) {
    let data = 8000 * 2 * 10_u32;
    let mut wav = Vec::new();
    wav.extend(b"RIFF");
    wav.extend((36 + data).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    for part in [16_u32, 0x0001_0001, 8000, 16000, 0x0010_0002] {
        wav.extend(part.to_le_bytes());
    }
    wav.extend(b"data");
    wav.extend(data.to_le_bytes());
    wav.resize(wav.len() + data as usize, 0);
    fs::write(file, wav).unwrap();
}

#[track_caller]
fn until(runtime: &Runtime, what: &str, happened: impl Fn(&Snapshot) -> bool) -> Snapshot {
    let start = Instant::now();
    loop {
        let snapshot = runtime.snapshot();
        if happened(&snapshot) {
            return snapshot;
        }
        assert!(start.elapsed().as_secs() < 20, "never {what}: {snapshot:?}");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
#[ignore = "needs a sound device"]
fn files_play_pause_seek_and_resume_after_a_restart() {
    let folder = std::env::temp_dir().join(format!("ciel-windowless-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let files = [
        folder.join("Aria Vale - One.wav"),
        folder.join("Aria Vale - Two.wav"),
    ];
    files.iter().for_each(|file| silence(file));

    let runtime = Runtime::open(&folder.join("profile"), None).unwrap();
    runtime.player().set_volume(0.0);
    runtime.play_files(&files);
    let playing = until(&runtime, "played", |s| {
        s.now.playing && !s.now.loading && s.now.position >= 1
    });
    assert_eq!(playing.now.track.as_ref().unwrap().title, "One");
    assert_eq!((playing.queue.len(), playing.at), (2, 0));
    assert_eq!(playing.now.duration, 10);

    runtime.player().play_pause();
    let paused = until(&runtime, "paused", |s| !s.now.playing);
    thread::sleep(Duration::from_millis(1200));
    assert!(runtime.snapshot().now.position <= paused.now.position + 1);

    runtime.player().seek(6.0);
    until(&runtime, "sought", |s| s.now.position == 6);
    drop(runtime);

    let again = Runtime::open(&folder.join("profile"), None).unwrap();
    let back = until(&again, "came back", |s| s.now.track.is_some());
    assert_eq!(back.now.track.unwrap().title, "One");
    assert!(!back.now.playing);
    assert_eq!(back.now.position, 6);
    again.player().set_volume(0.0);
    again.player().play_pause();
    until(&again, "played on", |s| {
        s.now.playing && s.now.position >= 7
    });
    drop(again);
    fs::remove_dir_all(folder).unwrap();
}
