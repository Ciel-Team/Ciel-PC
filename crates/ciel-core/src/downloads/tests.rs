use super::*;

fn folders(name: &str) -> Downloads {
    let root = std::env::temp_dir().join(format!("ciel-downloads-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    Downloads::at(&root)
}

#[test]
fn names_files_as_2x_does() {
    assert_eq!(clean_name("AC/DC: Back in Black?"), "AC-DC- Back in Black-");
    assert_eq!(clean_name("  Song...  "), "Song");
    assert_eq!(clean_name("con"), "Track");
    assert_eq!(clean_name("COM1.txt"), "Track");
    assert_eq!(clean_name("Compass"), "Compass");
    assert_eq!(clean_name(""), "Track");
    assert_eq!(clean_name(&"a".repeat(200)).len(), 150);
}

#[test]
fn saves_lists_and_removes_with_what_belongs_to_it() {
    let downloads = folders("life");
    let album = Some("Album");
    let first = downloads
        .save_song("A", album, "Song", "M4A", b"one")
        .unwrap();
    let second = downloads
        .save_song("A", album, "Song", "flac", b"two")
        .unwrap();
    assert_eq!(first, downloads.songs.join("A/Album/Song.m4a"));
    assert_eq!(second.file_name().unwrap(), "Song (2).flac");
    assert!(downloads.save_song("x", None, "y", "exe", b"no").is_err());
    let lyrics = downloads
        .save_lyrics(&first, "lrc", "[00:01.00]Hi")
        .unwrap();
    assert_eq!(lyrics, downloads.songs.join("A/Album/Song.lrc"));
    let art = downloads.save_art("A", "Album", "mp4", b"clip").unwrap();
    assert_eq!(art, downloads.songs.join("A/Album/cover.mp4"));
    assert_eq!(
        downloads.art_for(Some(&first), "Album", "A"),
        Some(art.clone())
    );
    let listed = downloads.list();
    assert_eq!(listed.len(), 2);
    assert_eq!(
        listed.iter().find(|f| f.path == first).unwrap().lyrics,
        Some("lrc")
    );
    assert_eq!(downloads.lyrics_for(&first).unwrap().1, "[00:01.00]Hi");
    let left = [("Album".to_owned(), "A".to_owned())];
    downloads.remove(&first, "Album", "A", &left).unwrap();
    assert!(art.exists() && !first.exists());
    assert!(downloads.lyrics_for(&second).is_none());
    downloads.remove(&second, "Album", "A", &[]).unwrap();
    assert!(!art.exists());
    // Nothing left of the album or the artist, so their folders went too.
    assert!(!downloads.songs.join("A").exists() && downloads.songs.exists());
    // A song on no album goes straight in its artist's folder.
    let single = downloads.save_song("B", None, "One", "m4a", b"x").unwrap();
    assert_eq!(single, downloads.songs.join("B/One.m4a"));
    assert!(
        downloads
            .remove(&downloads.songs.join("../lyrics"), "", "", &[])
            .is_err()
    );
    let _ = fs::remove_dir_all(downloads.songs.parent().unwrap());
}

#[test]
fn finds_songs_in_folders_inside_folders() {
    let downloads = folders("local");
    let inner = downloads.songs.join("Album");
    fs::create_dir_all(&inner).unwrap();
    fs::write(inner.join("1.flac"), b"x").unwrap();
    fs::write(downloads.songs.join("cover.jpg"), b"x").unwrap();
    assert_eq!(songs_in(&downloads.songs), [inner.join("1.flac")]);
    let _ = fs::remove_dir_all(downloads.songs.parent().unwrap());
}
