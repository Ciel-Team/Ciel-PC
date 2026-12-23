use std::{
    io::{BufRead, BufReader},
    net::TcpListener,
    sync::{Arc, Mutex},
    thread,
};

use super::*;

type Held = Arc<Mutex<Vec<(Value, Vec<u8>)>>>;

/// A Drive that keeps files in memory: each is its metadata, with an id, and its bytes.
fn server(held: Held) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut reader = BufReader::new(stream.unwrap());
            let (mut first, mut length) = (String::new(), 0);
            reader.read_line(&mut first).unwrap();
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let Some((name, value)) = line.trim_end().split_once(": ") else {
                    break;
                };
                if name.eq_ignore_ascii_case("content-length") {
                    length = value.parse().unwrap();
                }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            let reply = answer(&held, &first, &body);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                reply.len()
            );
            reader.get_mut().write_all(head.as_bytes()).unwrap();
            reader.get_mut().write_all(&reply).unwrap();
        }
    });
    address
}

fn answer(held: &Held, first: &str, body: &[u8]) -> Vec<u8> {
    let mut words = first.split_whitespace();
    let (method, path) = (words.next().unwrap(), words.next().unwrap());
    let path = path.split('?').next().unwrap();
    let mut files = held.lock().unwrap();
    let at = |files: &[(Value, Vec<u8>)], id: &str| files.iter().position(|f| f.0["id"] == id);
    if method == "GET" {
        if let Some(id) = path.strip_prefix("/drive/v3/files/") {
            return files[at(&files, id).unwrap()].1.clone();
        }
        let list: Vec<Value> = files.iter().map(|f| f.0.clone()).collect();
        return json!({ "files": list }).to_string().into_bytes();
    }
    // A multipart upload: the metadata, then the bytes.
    let find = |from: usize, mark: &[u8]| {
        from + body[from..]
            .windows(mark.len())
            .position(|w| w == mark)
            .unwrap()
    };
    let start = find(0, b"\r\n\r\n") + 4;
    let end = find(start, b"\r\n--");
    let mut metadata: Value = serde_json::from_slice(&body[start..end]).unwrap();
    let data = find(end + 2, b"\r\n\r\n") + 4;
    let bytes = body[data..body.len() - BOUNDARY.len() - 6].to_vec();
    match path.strip_prefix("/upload/drive/v3/files/") {
        Some(id) => {
            let at = at(&files, id).unwrap();
            files[at].1 = bytes;
        }
        None => {
            metadata["id"] = json!(format!("f{}", files.len()));
            files.push((metadata, bytes));
        }
    }
    b"{}".to_vec()
}

fn play(id: &str) -> Session {
    Session {
        id: id.into(),
        video_id: "dQw4w9WgXcQ".into(),
        title: "Harbour".into(),
        artist: "Vell".into(),
        started_at: 1_798_000_000_000,
        listened_ms: 200_000,
        counted: true,
        ..Session::default()
    }
}

#[test]
fn backs_up_like_a_phone_and_counts_no_play_twice() {
    let held = Held::default();
    let drive = Drive {
        root: server(held.clone()),
        token: "t".into(),
    };
    let settings = json!({ "lyrics": true });
    let files = [("settings", &settings)];
    // The phone has one play.
    drive
        .push("phone", "Pixel", "3.0.0", &[], vec![play("p1")])
        .unwrap();
    // This computer restored that play and has one of its own.
    let mine = vec![play("p1"), play("d1")];
    let done = drive
        .push("pc", "Desk", "3.0.0", &files, mine.clone())
        .unwrap();
    assert_eq!(done, ("pc".to_owned(), 1));

    let devices = drive.devices().unwrap();
    let names: HashSet<&str> = devices.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, HashSet::from(["Pixel", "Desk"]));
    let desk = devices.iter().find(|d| d.id == "pc").unwrap();
    for field in [
        "schema",
        "deviceId",
        "ownerInstall",
        "updatedAt",
        "months",
        "settings",
    ] {
        assert!(!desk.manifest[field].is_null(), "{field}");
    }
    let bytes = serde_json::to_vec(&drive.fetch(desk).unwrap()).unwrap();
    let read = crate::backup::read(&bytes).unwrap();
    let ids: Vec<&str> = read.sessions.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["d1"]);
    assert_eq!(read.settings["settings"]["lyrics"], json!(true));

    // Nothing new, so no month is sent again.
    let again = drive.push("pc", "Desk", "3.0.0", &files, mine).unwrap();
    assert_eq!(again, ("pc".to_owned(), 0));
    assert_eq!(held.lock().unwrap().len(), 4);
}

#[test]
fn takes_only_the_code_meant_for_this_sign_in() {
    let asked = consent_url(
        "id",
        "http://127.0.0.1:5",
        "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk",
        "s",
    );
    assert!(asked.contains("code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"));
    assert!(code_in("GET /favicon.ico HTTP/1.1", "s").is_none());
    assert!(code_in("GET /?state=other&code=x HTTP/1.1", "s").is_none());
    let code = code_in("GET /?state=s&code=4%2Fab HTTP/1.1", "s");
    assert_eq!(code.unwrap().unwrap(), "4/ab");
    assert!(
        code_in("GET /?state=s&error=access_denied HTTP/1.1", "s")
            .unwrap()
            .is_err()
    );
}
