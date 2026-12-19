//! The files in `fixtures/profile-2.0.5` were written by Ciel 2.0.5's own code.

use std::{fs, path::Path};

use ciel_core::store::{JsonFile, Layout, Library, Store};
use serde_json::json;

const NAMES: [&str; 6] = [
    "CielLibrary/config/settings.json",
    "CielLibrary/config/playback.json",
    "ciel-desktop.json",
    "ciel-extension.json",
    "ciel-connect.json",
    "ciel-addons.json",
];

fn fixtures() -> &'static Path {
    Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/profile-2.0.5"
    ))
}

/// A copy to work on, in a folder of its own.
fn copy(test: &str) -> std::path::PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(test);
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(folder.join("CielLibrary/config")).unwrap();
    for name in NAMES {
        fs::copy(fixtures().join(name), folder.join(name)).unwrap();
    }
    folder
}

#[test]
fn a_profile_from_2_0_5_is_saved_unchanged() {
    let profile = copy("unchanged");
    let library = Library::open(&profile, None).unwrap();
    let mut store = Store::open(&profile, &library).unwrap();
    // Adding something and taking it away again makes every file be written anew.
    for file in [
        &mut store.settings,
        &mut store.playback,
        &mut store.desktop,
        &mut store.extension,
        &mut store.connect,
        &mut store.addons,
    ] {
        file.set("added", json!(1));
        file.remove("added");
    }
    for name in NAMES {
        fs::remove_file(profile.join(name)).unwrap();
    }
    store.save().unwrap();
    for name in NAMES {
        let (before, after) = (
            fs::read(fixtures().join(name)),
            fs::read(profile.join(name)),
        );
        assert!(before.unwrap() == after.unwrap(), "{name} changed");
    }
}

#[test]
fn a_change_keeps_the_entries_ciel_does_not_know() {
    let path = copy("unknown").join(NAMES[0]);
    let mut settings = JsonFile::open(path.clone(), Layout::Pretty).unwrap();
    settings.set("theme", json!("light"));
    settings.save().unwrap();
    let before = fs::read_to_string(fixtures().join(NAMES[0])).unwrap();
    let expected = before.replacen(r#""theme": "dark""#, r#""theme": "light""#, 1);
    assert_ne!(before, expected);
    assert_eq!(fs::read_to_string(path).unwrap(), expected);
}

#[test]
fn a_damaged_file_is_set_aside() {
    let path = copy("damaged").join(NAMES[0]);
    fs::write(&path, "{\"theme\": \"da").unwrap();
    let settings = JsonFile::open(path.clone(), Layout::Pretty).unwrap();
    assert_eq!(settings.get("theme"), None);
    assert!(!path.exists());
    let aside = fs::read_to_string(path.with_file_name("settings.json.damaged")).unwrap();
    assert_eq!(aside, "{\"theme\": \"da");
}

#[test]
fn a_library_that_cannot_be_written_falls_back_and_stays_there() {
    let profile = copy("library");
    fs::remove_dir_all(profile.join("CielLibrary")).unwrap();
    let blocked = profile.join("a-file");
    fs::write(&blocked, "").unwrap();
    let fallback = profile.join("CielLibrary");
    let first = Library::open(&profile, Some(blocked.join("Ciel"))).unwrap();
    assert_eq!(first.root, fallback);
    let second = Library::open(&profile, Some(profile.join("Music"))).unwrap();
    assert_eq!(second.root, fallback);
}
