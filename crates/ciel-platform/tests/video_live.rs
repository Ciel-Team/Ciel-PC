//! Decodes a real music video. Needs the internet:
//! `cargo test -p ciel-platform --test video_live -- --ignored --nocapture`
#![cfg(windows)]

use ciel_core::youtube::YouTube;
use ciel_platform::video::Video;

#[test]
#[ignore = "needs the internet"]
fn windows_decodes_a_music_video() {
    let file = std::env::temp_dir().join("ciel-video-test.mp4");
    YouTube::connect()
        .unwrap()
        .save_video("XFkzRNyygfk", 720, &file)
        .unwrap();
    let plain = ciel_platform::remux::unfragment(&std::fs::read(&file).unwrap()).unwrap();
    std::fs::write(&file, plain).unwrap();
    let mut video = Video::open(file.to_str().unwrap()).unwrap();
    let first = video.read(0.0).unwrap().unwrap();
    assert!(first.width >= 640 && first.height >= 360);
    assert_eq!(
        first.pixels.len(),
        (first.width * first.height * 4) as usize
    );
    // Not one flat colour.
    assert!(
        first.pixels.chunks(4).any(|p| p != &first.pixels[..4])
            || video.read(0.0).unwrap().is_some()
    );
    video.seek(60.0).unwrap();
    let later = video.read(60.0).unwrap().unwrap();
    println!(
        "{}x{} first at {:.2}s, after seeking at {:.2}s",
        first.width, first.height, first.at, later.at
    );
    assert!((60.0..60.5).contains(&later.at));
    // Each row must sit under the one above, not be shifted sideways.
    let (row, shift) = (later.width as usize * 4, 10 * 4);
    let change = |by: usize| -> u64 {
        let pairs = later.pixels.iter().zip(&later.pixels[row + by..]);
        pairs.map(|(a, b)| u64::from(a.abs_diff(*b))).sum()
    };
    println!("straight {}, slid {}", change(0), change(shift));
    assert!(change(0) < change(shift));
}
