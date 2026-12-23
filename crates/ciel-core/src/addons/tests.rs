use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    thread,
};

use serde_json::json;

use super::*;

#[test]
fn reads_the_addresses_people_paste() {
    let tidied = |typed| tidy(typed).unwrap().to_string();
    assert_eq!(
        tidied("https://a.example/key/manifest.json?from=b"),
        "https://a.example/key?from=b"
    );
    assert_eq!(tidied(" https://a.example/abc/ "), "https://a.example/abc");
    assert!(tidy("file:///C:/song.flac").is_err() && tidy("hello").is_err());
    let base = tidy("https://a.example/t?from=b").unwrap();
    let asked = address(&base, &["stream", "1/../x?y"], &[("quality", "HIGH")]);
    assert_eq!(
        asked.as_str(),
        "https://a.example/t/stream/1%2F..%2Fx%3Fy?from=b&quality=HIGH"
    );
}

#[test]
fn refuses_what_it_cant_play() {
    assert!(place(&json!({ "url": "https://a.example/a.flac", "encrypted": "none" })).is_ok());
    for answer in [
        json!({ "url": "https://a.example/a.flac", "encrypted": true }),
        json!({ "url": "data:text/plain,hello" }),
        json!({ "url": "file:///C:/a.flac" }),
    ] {
        assert!(place(&answer).is_err(), "{answer}");
    }
    let why = place(&json!({ "error": "gone" })).unwrap_err();
    assert_eq!(why.to_string(), "gone");
}

/// A fake add-on with one ten-byte song.
fn serve() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let home = format!("http://{}", listener.local_addr().unwrap());
    let file = format!("{home}/file");
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let head: Vec<_> = lines
                .map_while(Result::ok)
                .take_while(|l| !l.is_empty())
                .collect();
            let path = head[0].split(' ').nth(1).unwrap();
            let (status, extra, body) = match path.split('?').next().unwrap() {
                "/manifest.json" => (
                    "200 OK",
                    String::new(),
                    json!({ "id": "x", "name": "Mine" }).to_string(),
                ),
                "/search" => (
                    "200 OK",
                    String::new(),
                    json!({ "tracks": [{ "id": 7, "title": "Song", "duration": 9 }, {}] })
                        .to_string(),
                ),
                "/stream/7" => ("200 OK", String::new(), json!({ "url": file }).to_string()),
                "/file" => {
                    let range = head.iter().find_map(|l| {
                        l.to_lowercase()
                            .strip_prefix("range: bytes=")
                            .map(str::to_owned)
                    });
                    let (from, to) = range.as_ref().unwrap().split_once('-').unwrap();
                    let (from, to): (usize, usize) = (from.parse().unwrap(), to.parse().unwrap());
                    let range = format!("Content-Range: bytes {from}-{to}/10\r\n");
                    ("206 Partial Content", range, "0123456789"[from..=to].into())
                }
                _ => ("404 Not Found", String::new(), String::new()),
            };
            let length = body.len();
            write!(stream, "HTTP/1.1 {status}\r\n{extra}Content-Length: {length}\r\nConnection: close\r\n\r\n{body}").unwrap();
        }
    });
    home
}

#[test]
fn finds_and_reads_a_song() {
    let addons = Addons::default();
    let addon = addons.identify(&serve()).unwrap();
    assert_eq!(addon.name(), "Mine");
    let found = addons.search(&addon, "song").unwrap();
    assert_eq!((found.len(), found[0].duration_sec), (1, Some(9.0)));
    assert_eq!(parts(&found[0].video_id), Some((&*addon.id, "7")));
    let file = addons.open(&addon, &found[0].video_id).unwrap();
    assert_eq!(
        (file.bytes, file.read(2, 5).unwrap()),
        (10, b"234".to_vec())
    );
}

#[test]
fn keeps_what_2x_saved() {
    let saved = json!({ "id": "a", "label": "", "baseUrl": "https://a.example", "enabled": false, "pickedQuality": "HIGH" });
    let addon: Addon = serde_json::from_value(saved.clone()).unwrap();
    assert_eq!((addon.name().as_str(), json!(addon)), ("a.example", saved));
}

#[test]
fn only_the_phones_own_addon_is_relayed() {
    // Any relaying phone may be asked for signatures, but nothing else at that service.
    let signatures = "https://signature.ciel.party";
    let asked = format!("{signatures}/v1/signatures?artist=a");
    assert!(super::relayed_by(&asked, signatures));
    let other = format!("{signatures}/other");
    assert!(!super::relayed_by(&other, signatures));
    let base = "https://addon.example/u/tok?key=1";
    assert!(super::relayed_by(
        "https://addon.example/u/tok/search?q=x&key=1",
        base
    ));
    assert!(super::relayed_by(
        "https://addon.example/u/tok/stream/abc?key=1",
        base
    ));
    assert!(!super::relayed_by(
        "https://addon.example/u/tok/search?q=x",
        base
    ));
    assert!(!super::relayed_by(
        "https://addon.example/u/other/search?key=1",
        base
    ));
    assert!(!super::relayed_by(
        "http://addon.example/u/tok/search?key=1",
        base
    ));
    assert!(!super::relayed_by(
        "https://addon.example/u/tok/stream/a/b?key=1",
        base
    ));
}
