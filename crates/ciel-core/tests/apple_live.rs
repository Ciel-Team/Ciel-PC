//! Tests against the real Apple Music: `cargo test -p ciel-core --test apple_live --
//! --ignored`.

use ciel_core::apple::{Apple, Quality};

#[test]
#[ignore = "needs the internet"]
fn finds_moving_covers_and_artists() {
    let apple = Apple::new("US");
    let song = apple.song_motion("Anti-Hero", "Taylor Swift", "Midnights");
    let song = song.unwrap().expect("a moving cover");
    let album = apple.album_motion("Midnights", "Taylor Swift").unwrap();
    assert!(album.is_some());
    let sizes = [Quality::Low, Quality::Auto].map(|quality| {
        let clip = apple.clip(&song, quality).unwrap();
        assert_eq!(&clip[4..8], b"ftyp");
        clip.len()
    });
    println!("low and auto: {sizes:?} bytes");
    assert!(sizes[0] < sizes[1]);
    for name in ["Taylor Swift", "Radiohead", "Adele"] {
        let art = apple.artist(name).unwrap().expect("an artist");
        println!("{name}: {art:#?}");
    }
    let none = apple.song_motion("No such song at all", "Nobody here", "");
    assert!(none.unwrap().is_none());
}
