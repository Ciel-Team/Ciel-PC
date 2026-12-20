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
    let first = downloads.save_song("A - Song", "M4A", b"one").unwrap();
    let second = downloads.save_song("A - Song", "flac", b"two").unwrap();
    assert_eq!(second.file_name().unwrap(), "A - Song (2).flac");
    assert!(downloads.save_song("x", "exe", b"no").is_err());
    downloads
        .save_lyrics("A - Song", "lrc", "[00:01.00]Hi")
        .unwrap();
    let art = downloads.save_art("A - Album", "mp4", b"clip").unwrap();
    assert_eq!(
        downloads.save_art("A - Album", "mp4", b"clip").unwrap(),
        art
    );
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
