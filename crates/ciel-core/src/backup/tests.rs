use super::*;

fn heard(id: &str, at: i64, counted: bool) -> Session {
    Session {
        id: id.into(),
        video_id: "ZVgHPSyEIqk".into(),
        title: "Let Down".into(),
        artist: "Radiohead, Someone".into(),
        album: Some("OK Computer".into()),
        album_id: Some("MPREb_1".into()),
        started_at: at,
        listened_ms: 60_000,
        counted,
        ..Session::default()
    }
}

#[test]
fn a_backup_goes_round_without_its_secrets() {
    let settings = json!({
        "theme": "dark",
        "listenbrainz": { "user": "me", "token": "keep-out" },
        "spotifyCookie": "keep-out",
    });
    let sessions = [
        heard("1", 1_700_000_000_000, true),
        heard("2", 1_700_000_100_000, false),
    ];
    let file = write("3.1.0", &[("settings", &settings)], &sessions);
    let text = file.to_string();
    assert!(!text.contains("keep-out"));
    assert_eq!(file["listening"].as_array().unwrap().len(), 1);
    let month = &file["listening"][0];
    assert_eq!(month["tracks"][0]["plays"], 1);
    assert_eq!(month["tracks"][0]["ms"], 120_000);
    assert_eq!(month["artists"][0]["name"], "Radiohead");
    assert_eq!(month["hours"].as_array().unwrap().len(), 24);

    let back = read(text.as_bytes()).unwrap();
    assert_eq!(back.sessions.len(), 2);
    assert_eq!(back.sessions[0].title, "Let Down");
    assert_eq!(back.settings["settings"]["theme"], "dark");
    assert_eq!(
        back.settings["settings"]["listenbrainz"],
        json!({ "user": "me" })
    );
}

#[test]
fn reads_the_phones_backup_and_refuses_others() {
    let phone = json!({
        "app": "ciel", "version": 1,
        "settings": { "dynamic_color": { "type": "bool", "value": "true" } },
        "replay": [{ "month": "2026-11", "history": [{
            "id": "s", "trackId": "v", "title": "T", "artist": "A",
            "startedAt": 1, "listenedMs": 5, "countedAsPlay": true }] }],
    });
    let read_back = read(phone.to_string().as_bytes()).unwrap();
    assert_eq!((read_back.sessions.len(), read_back.phone_settings), (1, 1));
    assert!(read(br#"{"app":"spotify","settings":{}}"#).is_err());
    assert!(read(br#"{"app":"ciel","version":9,"settings":{}}"#).is_err());
    assert!(read(b"[]").is_err());
}

#[test]
fn a_restore_never_takes_this_computers_ids() {
    let settings = json!({ "theme": "dark", "presenceId": "pc-a", "partyDeviceId": "pc-a" });
    let file = write("3.1.0", &[("settings", &settings)], &[]);
    assert!(!file.to_string().contains("pc-a"));
    let back = read(file.to_string().as_bytes()).unwrap();
    assert_eq!(back.settings["settings"].len(), 1);

    // A backup from before the ids were left out.
    let older = json!({ "app": "ciel", "version": 1, "settings": {
        "desktop.settings.presenceId": { "type": "string", "value": "\"pc-a\"" },
        "desktop.settings.theme": { "type": "string", "value": "\"dark\"" },
    } });
    let back = read(older.to_string().as_bytes()).unwrap();
    assert_eq!(
        back.settings["settings"].keys().collect::<Vec<_>>(),
        ["theme"]
    );
}
