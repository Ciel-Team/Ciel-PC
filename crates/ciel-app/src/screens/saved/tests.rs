//! Naming saved songs, and reading a real folder as Local Music does.

use super::*;
#[test]
fn a_file_is_named_by_its_tags_or_else_by_its_name() {
    let path = Path::new("Music/Ciel/songs/Daft Punk - One More Time.m4a");
    let bare = track_of(path, &Tags::default());
    assert_eq!(bare.title, "One More Time");
    assert_eq!(bare.artists[0].name, "Daft Punk");
    assert!(local::is_file(&bare.video_id));
    let tags = Tags {
        title: Some("Song".into()),
        artist: Some("A, B".into()),
        comment: Some(format!("{ADDRESS}abc123")),
        has_cover: true,
        ..Tags::default()
    };
    let tagged = track_of(path, &tags);
    assert_eq!(
        (tagged.video_id.as_str(), tagged.artists.len()),
        ("abc123", 2)
    );
    assert!(tagged.thumbnail.unwrap().starts_with("cover:"));
}

/// Every song in `CIEL_SAMPLES` is found and named, as Local Music lists a picked folder.
#[test]
#[ignore = "needs a folder of sample files: CIEL_SAMPLES=<folder>"]
fn a_folder_of_every_kind_is_listed() {
    let folder = PathBuf::from(std::env::var("CIEL_SAMPLES").expect("CIEL_SAMPLES"));
    let found = ciel_core::downloads::songs_in(&folder);
    let files = std::fs::read_dir(&folder).unwrap().count();
    assert_eq!(found.len(), files);
    for path in found {
        let entry = read(&path);
        println!(
            "{}: {:?}, {:?} s",
            path.display(),
            entry.track.title,
            entry.track.duration_sec
        );
        assert!(!entry.track.title.is_empty() && entry.track.duration_sec.is_some_and(|s| s > 0.5));
    }
}
