//! Checks what each service is sent (using a local test server) and what stays queued.

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    thread::{self, JoinHandle},
};

use serde_json::{Value, json};

use super::*;

/// Answers one request with `status` and `reply`, and hands back what was asked: the
/// request line, the `Authorization` header and the body.
fn server(status: u16, reply: Value) -> (String, JoinHandle<(String, String, Value)>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let asked = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream);
        let (mut first, mut authorization, mut length) = (String::new(), String::new(), 0);
        reader.read_line(&mut first).unwrap();
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let Some((name, value)) = line.trim_end().split_once(": ") else {
                break;
            };
            match name.to_lowercase().as_str() {
                "authorization" => authorization = value.to_owned(),
                "content-length" => length = value.parse().unwrap(),
                _ => {}
            }
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).unwrap();
        let reply = reply.to_string();
        let head = format!(
            "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            reply.len()
        );
        reader.get_mut().write_all(head.as_bytes()).unwrap();
        reader.get_mut().write_all(reply.as_bytes()).unwrap();
        // A form stays as the text it was sent as.
        let body = serde_json::from_slice(&body)
            .unwrap_or_else(|_| Value::from(String::from_utf8_lossy(&body).into_owned()));
        (first.trim_end().to_owned(), authorization, body)
    });
    (address, asked)
}

fn play() -> Session {
    Session {
        video_id: "dQw4w9WgXcQ".into(),
        title: "Harbour".into(),
        artist: "Vell, Orrin".into(),
        album: Some("Tides".into()),
        duration_sec: 200.0,
        started_at: 1_798_000_000_000,
        ..Session::default()
    }
}

fn lastfm(server: String) -> Service {
    Service::LastFm(LastFm {
        server,
        key: "K".into(),
        secret: "S".into(),
        user: "u".into(),
        session: "s".into(),
    })
}

#[test]
fn a_listen_reads_as_listenbrainz_wants_it() {
    let sent = listen(&play());
    let first = &sent["payload"][0];
    assert_eq!(first["listened_at"], 1_798_000_000);
    assert_eq!(first["track_metadata"]["release_name"], "Tides");
    let info = &first["track_metadata"]["additional_info"];
    assert_eq!(info["duration_ms"], 200_000);
    assert_eq!(playing_now(&play())["listen_type"], "playing_now");
    assert_eq!(playing_now(&play())["payload"][0].get("listened_at"), None);
}

#[test]
fn lastfm_is_sent_a_signed_form() {
    let (server, asked) = server(200, json!({ "scrobbles": {} }));
    lastfm(server).send(&play(), false).unwrap();
    let (request, _, body) = asked.join().unwrap();
    assert_eq!(request, "POST / HTTP/1.1");
    let body = body.as_str().unwrap();
    for part in [
        "method=track.scrobble",
        "artist=Vell%2C+Orrin",
        "timestamp=1798000000",
        "sk=s",
        "format=json",
        // MD5 of the parameters in name order, then the secret, worked out apart.
        "api_sig=9cb4e063c2991340e998b960f4aaff67",
    ] {
        assert!(body.contains(part), "{part} is not in {body}");
    }
    assert!(!body.contains("=S&"), "the secret is never sent");
}

#[test]
fn lastfm_says_no_in_the_body() {
    for (code, retry) in [(6, false), (9, true), (29, true)] {
        let (server, asked) = server(200, json!({ "error": code, "message": "no" }));
        let failure = lastfm(server).send(&play(), false).unwrap_err();
        assert_eq!((failure.retry, failure.message.as_str()), (retry, "no"));
        asked.join().unwrap();
    }
    // Nobody listening at all.
    let nobody = lastfm("http://127.0.0.1:1".into());
    assert!(nobody.send(&play(), false).unwrap_err().retry);
}

#[test]
fn resonance_is_sent_the_play() {
    let (server, asked) = server(201, json!({}));
    let account = Service::Resonance(Resonance {
        server,
        user: "a user".into(),
        key: "k".into(),
    });
    account.send(&play(), false).unwrap();
    let (request, authorization, body) = asked.join().unwrap();
    assert_eq!(request, "POST /api/v1/users/a%20user/listens HTTP/1.1");
    assert_eq!(authorization, "Bearer k");
    assert_eq!(
        body,
        json!({ "artist": "Vell, Orrin", "track": "Harbour", "album": "Tides",
                "duration_ms": 200_000, "listened_at": "2026-12-23T04:26:40Z" })
    );
}

#[test]
fn only_a_request_that_can_never_work_is_given_up() {
    for (status, retry) in [(400, false), (401, true), (429, true), (503, true)] {
        let (server, asked) = server(status, json!({ "error": "no" }));
        let account = Service::Resonance(Resonance {
            server,
            user: "u".into(),
            key: "k".into(),
        });
        let failure = account.send(&play(), false).unwrap_err();
        assert_eq!((failure.retry, failure.message.as_str()), (retry, "no"));
        asked.join().unwrap();
    }
}

#[test]
fn what_fails_for_now_waits_on_disk() {
    let folder = std::env::temp_dir().join(format!("ciel-scrobbles-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let failure = |retry| {
        Some(Err(Failure {
            retry,
            message: "no".into(),
        }))
    };
    let mut queue = Queue::open(&folder).unwrap();
    queue
        .add(&["down", "bad", "gone", "fine"], &play())
        .unwrap();
    queue.add(&["down"], &play()).unwrap();
    let mut asked = Vec::new();
    let left = queue.send(|service, _| {
        asked.push(service.to_owned());
        match service {
            "down" => failure(true),
            "bad" => failure(false),
            "gone" => None,
            _ => Some(Ok(())),
        }
    });
    // The second play for the service that is down isn't tried.
    assert_eq!(asked, ["down", "bad", "gone", "fine"]);
    assert_eq!(left.unwrap(), 2);
    let mut again = Queue::open(&folder).unwrap();
    assert_eq!(again.send(|_, _| Some(Ok(()))).unwrap(), 0);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn resonance_addresses() {
    assert_eq!(
        resonance_server(" music.example.com/ ").unwrap(),
        "https://music.example.com"
    );
    assert_eq!(
        resonance_server("http://192.168.1.4:8080").unwrap(),
        "http://192.168.1.4:8080"
    );
    for bad in [
        "",
        "ftp://x.com",
        "x.com/path",
        "a b.com",
        "https://u@x.com",
    ] {
        assert!(resonance_server(bad).is_err(), "{bad}");
    }
}
