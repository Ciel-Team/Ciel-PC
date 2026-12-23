//! The expected numbers come from the Android app's formulas run separately, so the two
//! sides are checked against each other.

use std::{
    net::{IpAddr, Ipv4Addr, TcpListener},
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    thread,
    time::Duration,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use p256::SecretKey;
use serde_json::{Value, json};
use tungstenite::Message;

use super::*;
use crate::connect::crypto::Channel;

const KEY: &str = "5fe606f852e508c27f03b085df0f260426e74408543e9121f9886b9ea8e4a408";
const CLIENT_SPKI: &str = "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEAhfmF/C2RDkoJ4+WmZ5pojpPLBUr321s32bluAKC1O0ZSn3ry5dxLS3aPKhaqHZaVvRfx1hZllLyiXxlMG5XlA==";
const SERVER_SPKI: &str = "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAE1lqTl3yqPRsIGFL/V6eeRl8WYFdzBLrq1QXdOkhYnPNQGF6JU3LfYiHqOhN1V+Rz/dtnVfBb1QfDxTP86ckShQ==";
const NOWHERE: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

fn me(id: &str) -> Me {
    Me {
        id: id.into(),
        name: format!("{id} name"),
        connect: None,
    }
}

#[test]
fn one_pairing_makes_the_other_as_the_apps_do() {
    let connect = connect_key(KEY);
    let connect = base64::engine::general_purpose::STANDARD.encode(connect);
    assert_eq!(connect, "U7z2+toleyJgtWPVLVVK99nctVco4wdt1qzxl5vFAOA=");
    assert_eq!(
        link_key(&connect),
        "bee5e59000cd9e11c7be852af2d569a83d7b9393f4cdbd4f196f318ce9a5e520"
    );
}

#[test]
fn the_shared_key_matches_the_apps() {
    let pair = |byte| KeyPair::from(SecretKey::from_slice(&[byte; 32]).unwrap());
    let (client, server) = (pair(0x11), pair(0x22));
    assert_eq!(public_key(&client), CLIENT_SPKI);
    assert_eq!(public_key(&server), SERVER_SPKI);
    let ids = ["phone-1", "pc-1"];
    assert_eq!(
        shared_key(&client, SERVER_SPKI, "123456", ids).unwrap(),
        KEY
    );
    assert_eq!(
        shared_key(&server, CLIENT_SPKI, "123456", ids).unwrap(),
        KEY
    );
    assert!(shared_key(&client, "bm90IGEga2V5", "123456", ids).is_none());
}

#[test]
fn signatures_and_frames_match_the_apps() {
    let canonical = auth::canonical(
        "post",
        "/control",
        1_700_000_000_000,
        "000102030405060708090a0b",
        br#"{"action":"toggle"}"#,
    );
    assert_eq!(
        hex(&auth::hmac(KEY, &canonical)),
        "e1dd25f03f4c9e0d063082436070734db4eaafb14705b7df31663b6fcaf0aa1e"
    );
    let script = format!(
        "ciel-connect-v1|pc-1|phone-1|{}|{}",
        "0a".repeat(16),
        "0b".repeat(16)
    );
    let proof = |role: &str| hex(&auth::hmac(KEY, &format!("{role}|{script}")));
    assert_eq!(
        proof("c2s"),
        "4fad37e892b6adb495b42783e6fdf9ce0528be2e6117930689403f2fad5e8efd"
    );
    assert_eq!(
        proof("server"),
        "d0318f98039aed8946c8f01825b2fe0cb787aae434fa1f15efee3e1dab3e6040"
    );
    let piece = "AAECAwQFBgcICQoLTQZOCKVgcXxPBo0NPKYlqP/UQhVophKevqEKVu8n1d5c";
    assert_eq!(open_piece(KEY, piece).unwrap(), b"a piece of a song");
    assert!(open_piece("another key", piece).is_none());
    let sealed = seal_piece(KEY, b"back again");
    assert_eq!(open_piece(KEY, &sealed).unwrap(), b"back again");
}

#[test]
fn a_call_counts_once_and_only_with_the_right_key() {
    let mut verifier = auth::Verifier::default();
    let signed = auth::header("phone-1", KEY, "POST", "/control", b"{}");
    let ours = |id: &str| (id == "phone-1").then(|| KEY.to_owned());
    let mut check =
        |header: &str, body: &[u8]| verifier.verify("POST", "/control", Some(header), body, ours);
    assert_eq!(check(&signed, b"changed"), None);
    assert_eq!(check(&signed, b"{}").as_deref(), Some("phone-1"));
    assert_eq!(check(&signed, b"{}"), None);
    let other = auth::header("phone-1", "wrong", "POST", "/control", b"{}");
    assert_eq!(check(&other, b"{}"), None);
    let old = "v2 phone-1 1000 aa bb";
    assert_eq!(check(old, b"{}"), None);
}

#[test]
fn a_request_is_read_and_an_oversized_one_refused() {
    let raw = b"POST /play?x=1 HTTP/1.1\r\nContent-Length: 2\r\nX-Ciel-Auth: v2 a\r\n\r\nhi";
    let request = http::read(&mut &raw[..], 16).unwrap();
    assert_eq!((request.method.as_str(), request.path()), ("POST", "/play"));
    assert_eq!(request.headers[auth::HEADER], "v2 a");
    assert_eq!(request.body, b"hi");
    assert!(http::read(&mut &raw[..], 1).is_none());
}

#[test]
fn requests_follow_one_another_on_a_held_line() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        let mut line = listener.accept().unwrap().0;
        http::serve_line(&mut line, 64, |request| {
            let body = String::from_utf8_lossy(&request.body).into_owned();
            (200, format!("{} {} {body}", request.method, request.path()))
        });
    });
    let mut line = std::net::TcpStream::connect(address).unwrap();
    for name in ["start", "finish"] {
        let target = format!("/files/{name}");
        let (status, reply) = http::ask(&mut line, "POST", &target, Some("v2 x"), "{}").unwrap();
        assert_eq!((status, reply), (200, format!("POST /files/{name} {{}}")));
    }
    drop(line);
    server.join().unwrap();
}

#[test]
fn two_devices_pair_over_the_network_and_call_each_other() {
    let code = pair::new_code();
    assert_eq!(code.len(), 6);
    let (shown, wanted) = (me("tv-1"), code.clone());
    let (kept, keeps) = std::sync::mpsc::channel();
    let server = http::Server::start(0, 16_384, move |request, from| {
        let (status, reply, device) =
            pair::answer(&shown, &wanted, &request.body, from, 4000, |_| false);
        if let Some(device) = device {
            kept.send(device).unwrap();
        }
        (status, reply)
    })
    .unwrap();
    let wrong = if code == "100000" { "100001" } else { "100000" };
    let mut computer = me("pc-1");
    computer.connect = Some(Peer {
        id: "c-1".into(),
        form: "laptop".into(),
        ..Peer::default()
    });
    let refused = pair::pair_with(&computer, "127.0.0.1", server.port, wrong, 47801);
    assert!(refused.unwrap_err().to_string().contains("didn’t match"));
    let theirs = pair::pair_with(&computer, "127.0.0.1", server.port, &code, 47801).unwrap();
    let ours = keeps.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(theirs.key, ours.key);
    assert_eq!((theirs.id.as_str(), theirs.port), ("tv-1", 4000));
    assert_eq!((ours.id.as_str(), ours.port), ("pc-1", 47801));
    assert_eq!(ours.host.as_deref(), Some("127.0.0.1"));
    // Who each is to Connect goes along, for the side that says.
    assert_eq!(
        (ours.connect.clone(), theirs.connect.clone()),
        (computer.connect, None)
    );

    // The TV then calls the computer with that key.
    let key = ours.key;
    let remote = http::Server::start(0, 16_384, move |request, _| {
        let header = request.headers.get(auth::HEADER).map(String::as_str);
        let who = auth::Verifier::default().verify(
            &request.method,
            &request.target,
            header,
            &request.body,
            |_| Some(key.clone()),
        );
        match who {
            Some(who) => (200, who),
            None => (401, "unknown".into()),
        }
    })
    .unwrap();
    let computer = Device {
        port: remote.port,
        host: Some("127.0.0.1".into()),
        ..theirs
    };
    let wait = Duration::from_secs(5);
    let answered = call(&computer, &me("tv-1"), "/control", Some("{}"), wait).unwrap();
    assert_eq!(answered, "tv-1");
    assert_eq!(
        call(&computer, &me("tv-1"), "/now", None, wait).unwrap(),
        "tv-1"
    );
    let stranger = Device {
        key: "not it".into(),
        ..computer
    };
    let refused = call(&stranger, &me("tv-1"), "/now", None, wait).unwrap_err();
    assert!(refused.to_string().contains("no longer knows"));
}

#[test]
fn the_app_asks_things_over_the_line_the_computer_holds() {
    // `socket::hold` dials the fixed port; skip rather than fail if it's taken.
    let Ok(listener) = TcpListener::bind(("127.0.0.1", SOCKET_PORT)) else {
        return;
    };
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    let phone = thread::spawn({
        let stop = stop.clone();
        move || {
            let mut line = tungstenite::accept(listener.accept().unwrap().0).unwrap();
            let hello: Value =
                serde_json::from_str(line.read().unwrap().to_text().unwrap()).unwrap();
            let theirs = "0b".repeat(16);
            let script = format!(
                "ciel-connect-v1|pc-1|phone-1|{}|{theirs}",
                hello["nonce"].as_str().unwrap()
            );
            let proof = |role: &str| auth::hmac(KEY, &format!("{role}|{script}"));
            let reply =
                json!({"t":"hello","id":"phone-1","nonce":theirs,"proof":hex(&proof("server"))});
            line.send(Message::text(reply.to_string())).unwrap();
            let ready: Value =
                serde_json::from_str(line.read().unwrap().to_text().unwrap()).unwrap();
            assert_eq!(ready["proof"], hex(&proof("client")));
            // As `LinkChannel(key, script, client = false)`.
            let mut channel = Channel::new(&proof("s2c"), &proof("c2s"));
            let ask = json!({"t":"req","id":"1","method":"POST","path":"/control",
                "auth":"v2 x","body":STANDARD.encode(r#"{"action":"next"}"#)});
            line.send(Message::binary(channel.seal(ask.to_string().as_bytes())))
                .unwrap();
            let answer = channel.open(&line.read().unwrap().into_data()).unwrap();
            let answer: Value = serde_json::from_slice(&answer).unwrap();
            stop.store(true, Relaxed);
            answer
        }
    });
    let device = Device {
        id: "phone-1".into(),
        name: "Phone".into(),
        key: KEY.into(),
        host: Some("127.0.0.1".into()),
        ..Device::default()
    };
    let up = AtomicBool::new(false);
    let held = socket::hold(
        &device,
        &me("pc-1"),
        &stop,
        || up.store(true, Relaxed),
        |method, path, signed, body| {
            assert_eq!((method, path, signed), ("POST", "/control", Some("v2 x")));
            (200, String::from_utf8_lossy(body).into_owned())
        },
    );
    let answer = phone.join().unwrap();
    assert!(up.load(Relaxed), "{held:?}");
    assert_eq!(answer["t"], "res");
    assert_eq!(answer["id"], "1");
    assert_eq!(answer["status"], 200);
    assert_eq!(answer["text"], r#"{"action":"next"}"#);
}

#[test]
fn only_this_network_is_answered() {
    assert!(is_local(NOWHERE));
    assert!(is_local("192.168.1.9".parse().unwrap()));
    assert!(!is_local("8.8.8.8".parse().unwrap()));
}
