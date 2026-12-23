use super::*;
use crate::store::Library;

fn local(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect()
}

#[test]
fn browser_settings_land_where_three_keeps_them() {
    let carried = settings(&local(&[
        ("ciel:theme", "dark"),
        ("app.ciel.haze:live-background:v1", "off"),
        ("app.ciel.haze:welcome-complete:v1", "yes"),
        (
            "ciel:player",
            r#"{"volume":0.5,"automix":true,"showNerdStats":true}"#,
        ),
        ("ciel:karaoke-level", "0.4"),
        (
            "ciel:sleep-timer",
            r#"{"fadeOut":false,"customMinutes":45}"#,
        ),
        ("ciel:apple", r#"{"state":{"motion":true},"version":1}"#),
        ("ciel:lyrics", "not json"),
        ("ciel:presence-id", "abc"),
    ]));
    let get = |key: &str| {
        carried
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v.clone())
    };
    assert_eq!(
        get("look"),
        Some(json!({ "theme": "dark", "liveBackground": false, "welcomed": true }))
    );
    assert_eq!(
        get("player"),
        Some(
            json!({ "volume": 0.5, "automix": true, "showNerdStats": true, "karaokeLevel": 0.4, "sleepFadeOut": false, "sleepMinutes": 45 })
        )
    );
    assert_eq!(get("apple"), Some(json!({ "motion": true })));
    assert_eq!(get("lyrics"), None, "an unreadable value is left out");
    assert_eq!(get("presenceId"), Some(json!("abc")));
}

#[test]
fn an_export_is_carried_in_once_and_replaces_nothing() {
    let root = std::env::temp_dir().join(format!("ciel-migration-{}", fastrand::u64(..)));
    let (profile, music) = (root.join("profile"), root.join("music"));
    fs::create_dir_all(profile.join(FOLDER).join("local")).unwrap();
    fs::write(profile.join(FOLDER).join("local/a.mp3"), b"sound").unwrap();
    let session = json!({ "id": "s1", "videoId": "v", "title": "T", "artist": "A", "album": null, "albumId": null, "artwork": null, "durationSec": 3, "startedAt": 1, "listenedMs": 1, "counted": true });
    let export = json!({
        "version": 1, "app": "2.1.0", "exportedAt": 99,
        "localStorage": { "ciel:theme": "light", "ciel:presence-id": "old" },
        "replay": [session, session],
        "localMusic": [{ "name": "A - Song.mp3", "file": "local/a.mp3" }, { "name": "x.mp3", "file": "../escape.mp3" }],
    });
    fs::write(export_file(&profile), export.to_string()).unwrap();
    let library = Library::open(&profile, Some(music.clone())).unwrap();
    let mut store = Store::open(&profile, &library).unwrap();
    store.settings.set("presenceId", json!("mine"));

    let carried = import(&profile, &mut store, &music).unwrap().unwrap();
    assert_eq!(
        carried,
        Carried {
            settings: 1,
            sessions: 1,
            songs: 1
        }
    );
    assert_eq!(
        store.settings.get("presenceId"),
        Some(&json!("mine")),
        "3.0's own value stays"
    );
    assert_eq!(
        fs::read(music.join(LOCAL_FOLDER).join("A - Song.mp3")).unwrap(),
        b"sound"
    );
    assert_eq!(
        store.settings.get("localMusic").unwrap()["folders"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(export_file(&profile).exists(), "the export is left alone");

    assert_eq!(
        import(&profile, &mut store, &music).unwrap(),
        None,
        "the same export is read once"
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn settings_come_from_the_browser_storage_when_there_is_no_export() {
    let root = std::env::temp_dir().join(format!("ciel-browser-{}", fastrand::u64(..)));
    let (profile, music) = (root.join("profile"), root.join("music"));
    let storage = profile.join("Local Storage").join("leveldb");
    fs::create_dir_all(&storage).unwrap();
    let latin = |text: &str| [&[1], text.as_bytes()].concat();
    let wide = |text: &str| {
        let units = text.encode_utf16().flat_map(u16::to_le_bytes);
        std::iter::once(0).chain(units).collect::<Vec<u8>>()
    };
    let mut db = rusty_leveldb::DB::open(&storage, rusty_leveldb::Options::default()).unwrap();
    let mut put = |origin: &str, key: &str, value: Vec<u8>| {
        let key = [format!("_{origin}\0").into_bytes(), latin(key)].concat();
        db.put(&key, &value).unwrap();
    };
    put(
        "app://ciel",
        "ciel:party",
        wide(r#"{"nickname":"Ñandú 🎵"}"#),
    );
    put(
        "app://ciel",
        "app.ciel.haze:own-library:v1",
        latin(r#"{"liked":[],"picks":[{"name":"A","id":"UC1"},{"name":"B","id":null}]}"#),
    );
    put("http://localhost:5173", "ciel:theme", latin("light"));
    db.close().unwrap();

    let library = Library::open(&profile, Some(music.clone())).unwrap();
    let mut store = Store::open(&profile, &library).unwrap();
    let carried = import(&profile, &mut store, &music).unwrap().unwrap();
    assert_eq!(carried.settings, 3);
    let get = |key: &str| store.settings.get(key).cloned();
    assert_eq!(get("partyNickname"), Some(json!("Ñandú 🎵")));
    assert_eq!(
        get("seedArtists"),
        Some(json!([{ "name": "A", "browseId": "UC1" }]))
    );
    assert_eq!(get("ownLibrary"), Some(json!({ "liked": [] })));
    assert_eq!(get("look"), None, "only Ciel's own window is read");
    assert!(!profile.join(FOLDER).join("browser-copy").exists());
    assert_eq!(import(&profile, &mut store, &music).unwrap(), None);
    fs::remove_dir_all(root).unwrap();
}
