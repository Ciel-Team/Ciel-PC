//! One pairing, both halves: this computer against a stand-in phone, written from
//! the Android app's side.

use std::{
    net::TcpListener,
    sync::mpsc::{Receiver, channel},
    thread,
    time::Duration,
};

use base64::{Engine, prelude::BASE64_STANDARD};
use ciel_core::{
    connect::{
        crypto::{Channel, KeyPair, nonce, session_keys},
        protocol::{DEFAULT_PORT, VERSION},
    },
    link::{self, Device, Me},
    store::{Library, Store},
};
use serde_json::{Value, json};
use tungstenite::Message as Frame;

use super::tests::{open, scratch};
use crate::{Runtime, online::Online};

/// A paired phone listening for the computer: what it hears once both said a sealed Ready,
/// with `answer` sent back to a "link" message. `None` where the port is taken.
fn phone(port: u16, key: [u8; 32], answer: Option<Value>) -> Option<(u16, Receiver<Value>)> {
    let listener = TcpListener::bind(("127.0.0.1", port)).ok()?;
    let port = listener.local_addr().unwrap().port();
    let (heard, hears) = channel();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let Ok(mut socket) = tungstenite::accept(stream) else {
                continue;
            };
            let Ok(hello) = socket.read() else { continue };
            let hello: Value = serde_json::from_str(hello.to_text().unwrap()).unwrap();
            let client_nonce = BASE64_STANDARD
                .decode(hello["nonce"].as_str().unwrap())
                .unwrap();
            let server_nonce = nonce();
            let back = json!({ "t": "hello", "v": VERSION, "id": "phone-1", "name": "Pixel",
                "platform": "android", "form": "phone", "app": "3.1",
                "nonce": BASE64_STANDARD.encode(server_nonce), "known": true });
            socket.send(Frame::text(back.to_string())).unwrap();
            let (c2s, s2c) = session_keys(&key, &client_nonce, &server_nonce);
            let mut sealed = Channel::new(&s2c, &c2s);
            // The computer proves the key first; a wrong one doesn't open.
            let Ok(ready) = socket.read() else { continue };
            assert!(sealed.open(&ready.into_data()).is_some(), "the wrong key");
            let ready = sealed.seal(br#"{"t":"ready","name":"Pixel"}"#);
            socket.send(Frame::binary(ready)).unwrap();
            heard.send(json!({ "t": "connected" })).unwrap();
            while let Ok(frame) = socket.read() {
                let Some(plain) = sealed.open(&frame.into_data()) else {
                    continue;
                };
                let message: Value = serde_json::from_slice(&plain).unwrap();
                if message["t"] == "link"
                    && let Some(answer) = &answer
                {
                    let answer = sealed.seal(answer.to_string().as_bytes());
                    socket.send(Frame::binary(answer)).unwrap();
                }
                if heard.send(message).is_err() {
                    return;
                }
            }
        }
    });
    Some((port, hears))
}

fn wait(what: &str, done: impl Fn() -> bool) {
    for _ in 0..200 {
        if done() {
            return;
        }
        thread::sleep(Duration::from_millis(100));
    }
    panic!("never: {what}");
}

/// The Link id of a phone paired with Connect.
fn linked(runtime: &Runtime, id: &str) -> Option<String> {
    let view = runtime.connect().watch().borrow().clone();
    let phone = view.devices.into_iter().find(|d| d.paired && d.id == id)?;
    phone.link
}

#[test]
fn a_code_pairs_a_phone_with_connect_too() {
    let root = scratch();
    let here = open(&root);
    let link = here.link();
    link.show_code().unwrap();
    let showing = link.view().pairing.unwrap();
    let port: u16 = showing
        .link
        .split("p=")
        .nth(1)
        .unwrap()
        .split('&')
        .next()
        .unwrap()
        .parse()
        .unwrap();

    // What a phone sends for a scanned or typed code, and keeps from the answer.
    let pair = KeyPair::generate();
    let body = json!({ "code": showing.code, "phoneId": "link-1", "phoneName": "Pixel",
        "kind": "phone", "port": 4000, "pub": link::public_key(&pair), "protocol": 2,
        "connect": { "id": "phone-1", "name": "Pixel", "platform": "android", "form": "phone" } });
    let reply = ureq::post(format!("http://127.0.0.1:{port}/pair"))
        .send(body.to_string())
        .unwrap()
        .body_mut()
        .read_to_string()
        .unwrap();
    let reply: Value = serde_json::from_str(&reply).unwrap();
    assert!(!reply["connect"]["id"].as_str().unwrap().is_empty());
    let theirs = reply["pub"].as_str().unwrap();
    let id = reply["tvId"].as_str().unwrap();
    let key = link::shared_key(&pair, theirs, &showing.code, ["link-1", id]).unwrap();

    wait("the phone is paired with Connect", || {
        linked(&here, "phone-1").as_deref() == Some("link-1")
    });
    // The computer dials it with the key made from the code's.
    if let Some((_, hears)) = phone(DEFAULT_PORT, link::connect_key(&key), None) {
        here.connect().start();
        let heard = hears.recv_timeout(Duration::from_secs(20)).unwrap();
        assert_eq!(heard["t"], "connected");
    } else {
        eprintln!("port {DEFAULT_PORT} is taken: not dialled");
    }

    // Forgetting the phone takes both halves.
    here.connect().forget("phone-1");
    assert!(link.view().devices.is_empty());
    drop(here);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_phone_paired_with_connect_is_linked_too() {
    let root = scratch();
    let kept = [7u8; 32];
    let text = BASE64_STANDARD.encode(kept);
    let answer = json!({ "t": "link", "id": "link-1", "name": "Pixel", "port": 4000 });
    let (port, hears) = phone(0, kept, Some(answer)).unwrap();

    // Paired before, as the Pair button leaves it: a key and no Link half.
    let library = Library::open(&root, Some(root.join("Music"))).unwrap();
    let mut store = Store::open(&root, &library).unwrap();
    let phones = json!([{ "id": "phone-1", "name": "Pixel", "platform": "android", "form": "phone",
        "key": text, "pairedAt": 0, "host": "127.0.0.1", "port": port }]);
    store.connect.set(
        "phones",
        json!({ "sealed": false, "data": phones.to_string() }),
    );
    let here = Runtime::start(Online::new(&root, store)).unwrap();
    here.connect().start();

    let next = || hears.recv_timeout(Duration::from_secs(20)).unwrap();
    assert_eq!(next()["t"], "connected");
    let hello = loop {
        let heard = next();
        if heard["t"] == "link" {
            break heard;
        }
    };
    wait("Link knows the phone", || {
        here.link().view().devices.iter().any(|d| d.id == "link-1")
    });
    wait("the two are joined", || {
        linked(&here, "phone-1").as_deref() == Some("link-1")
    });

    // The phone calls with the key made from Connect's, and is known.
    let computer = Device {
        id: hello["id"].as_str().unwrap().into(),
        name: "Computer".into(),
        key: link::link_key(&text),
        kind: "desktop".into(),
        host: Some("127.0.0.1".into()),
        port: hello["port"].as_u64().unwrap() as u16,
        connect: None,
    };
    let me = Me {
        id: "link-1".into(),
        name: "Pixel".into(),
        connect: None,
    };
    link::call(&computer, &me, "/now", None, Duration::from_secs(5)).unwrap();
    drop(here);
    let _ = std::fs::remove_dir_all(root);
}
