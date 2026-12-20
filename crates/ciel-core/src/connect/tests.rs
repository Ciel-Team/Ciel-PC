//! The handshake against a stand-in phone, written from `ConnectProtocol.kt`'s side.

use std::{net::TcpListener, sync::mpsc::channel, thread, time::Duration};

use base64::{Engine, prelude::BASE64_STANDARD};
use serde_json::{Value, json};
use tungstenite::Message as Frame;

use super::{
    crypto::{Channel, KeyPair, nonce, pairing_key, session_keys, transcript},
    link::{Own, greet},
    protocol::{Message, VERSION},
};

fn own() -> Own {
    Own {
        id: "pc-1".into(),
        name: "Desk".into(),
        form: "laptop".into(),
        app: "3.0.0".into(),
    }
}

/// Listens once: hello back, then pairs (key None) or resumes with the key it holds.
fn phone(key: Option<[u8; 32]>) -> (u16, thread::JoinHandle<[u8; 32]>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let phone = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut socket = tungstenite::accept(stream).unwrap();
        let text = |socket: &mut tungstenite::WebSocket<_>| -> Value {
            serde_json::from_str(socket.read().unwrap().to_text().unwrap()).unwrap()
        };
        let hello = text(&mut socket);
        let client_nonce = BASE64_STANDARD
            .decode(hello["nonce"].as_str().unwrap())
            .unwrap();
        let server_nonce = nonce();
        let back = json!({ "t": "hello", "v": VERSION, "id": "phone-1", "name": "Pixel", "platform": "android",
            "form": "phone", "app": "3.1", "nonce": BASE64_STANDARD.encode(server_nonce), "known": key.is_some() });
        socket.send(Frame::text(back.to_string())).unwrap();
        let resuming = key.is_some();
        let key = key.unwrap_or_else(|| {
            let offer = text(&mut socket);
            let theirs = BASE64_STANDARD
                .decode(offer["pub"].as_str().unwrap())
                .unwrap();
            let mine = KeyPair::generate();
            socket
                .send(Frame::text(
                    json!({ "t": "pair", "pub": BASE64_STANDARD.encode(&mine.public) }).to_string(),
                ))
                .unwrap();
            let shared = mine.agree(&theirs).unwrap();
            pairing_key(
                &shared,
                &transcript(
                    "pc-1",
                    "phone-1",
                    &client_nonce,
                    &server_nonce,
                    &theirs,
                    &mine.public,
                ),
            )
        });
        let (c2s, s2c) = session_keys(&key, &client_nonce, &server_nonce);
        let mut sealed = Channel::new(&s2c, &c2s);
        let ready = sealed.seal(br#"{"t":"ready","name":"Pixel"}"#);
        if resuming {
            // The computer proves the key first.
            assert!(sealed.open(&socket.read().unwrap().into_data()).is_some());
            socket.send(Frame::binary(ready)).unwrap();
        } else {
            // The phone's owner accepted the code.
            socket.send(Frame::binary(ready)).unwrap();
            assert!(sealed.open(&socket.read().unwrap().into_data()).is_some());
        }
        let state = sealed.seal(br#"{"t":"state","active":true,"playing":true,"positionMs":7,"durationMs":9,"volume":1,"repeat":"off","shuffle":false}"#);
        socket.send(Frame::binary(state)).unwrap();
        let _ = socket.read();
        key
    });
    (port, phone)
}

#[test]
fn a_phone_pairs_then_resumes_with_the_key_kept() {
    let (port, phone_side) = phone(None);
    let greeting = greet("127.0.0.1", port, &own(), Duration::from_secs(3)).unwrap();
    assert_eq!(greeting.hello.name, "Pixel");
    let (code_tx, code_rx) = channel();
    let (link, key) = greeting
        .pair(&own(), |code| code_tx.send(code).unwrap())
        .unwrap();
    assert_eq!(code_rx.recv().unwrap().len(), 6);
    let (outgoing_tx, outgoing) = channel::<Message>();
    let (heard_tx, heard) = channel();
    let runner =
        thread::spawn(move || link.run(&outgoing, |message| heard_tx.send(message).unwrap()));
    assert!(
        matches!(heard.recv_timeout(Duration::from_secs(3)).unwrap(), Message::State(state) if state.position_ms == 7)
    );
    drop(outgoing_tx);
    runner.join().unwrap();
    assert_eq!(
        phone_side.join().unwrap(),
        key,
        "both sides keep the same key"
    );

    let (port, phone_side) = phone(Some(key));
    let greeting = greet("127.0.0.1", port, &own(), Duration::from_secs(3)).unwrap();
    let link = greeting.resume(&key, &own()).unwrap();
    let (outgoing_tx, outgoing) = channel::<Message>();
    let (heard_tx, heard) = channel();
    let runner =
        thread::spawn(move || link.run(&outgoing, |message| heard_tx.send(message).unwrap()));
    assert!(matches!(
        heard.recv_timeout(Duration::from_secs(3)).unwrap(),
        Message::State(_)
    ));
    drop(outgoing_tx);
    runner.join().unwrap();
    phone_side.join().unwrap();
}
