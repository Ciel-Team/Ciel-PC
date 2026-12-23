use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    sync::Arc,
    thread,
};

use p256::ecdsa::{VerifyingKey, signature::Verifier};

use super::*;

/// A fake verification service that keeps nothing.
fn service() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let home = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut head = Vec::new();
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line.trim().is_empty() {
                    break;
                }
                head.push(line.trim().to_lowercase());
            }
            let length = head.iter().find_map(|l| l.strip_prefix("content-length: "));
            let mut body = vec![0; length.map_or(0, |n| n.parse().unwrap())];
            reader.read_exact(&mut body).unwrap();
            let (status, said) = match head[0].split(' ').nth(1).unwrap() {
                "/v1/challenge" => (200, json!({ "challenge": "c", "serverTime": now() })),
                "/v1/session" => {
                    let body: Value = serde_json::from_slice(&body).unwrap();
                    let key = serde_json::from_value(body["publicKey"].clone()).unwrap();
                    let signed = body["signature"].as_str().unwrap();
                    assert!(verifies(&key, "ciel-pair-session/v1\nc", signed));
                    (
                        200,
                        json!({ "token": "tok", "expiresAt": now() + 3_600_000 }),
                    )
                }
                _ => (404, json!({})),
            };
            let said = said.to_string();
            let length = said.len();
            write!(
                stream,
                "HTTP/1.1 {status} X\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{said}"
            )
            .unwrap();
        }
    });
    home
}

fn verifies(key: &Jwk, message: &str, signature: &str) -> bool {
    let (x, y) = (B64.decode(&key.x).unwrap(), B64.decode(&key.y).unwrap());
    let point = [vec![4], x, y].concat();
    let key = VerifyingKey::from_sec1_bytes(&point).unwrap();
    let signature = Signature::from_slice(&B64.decode(signature).unwrap()).unwrap();
    key.verify(message.as_bytes(), &signature).is_ok()
}

#[test]
fn a_phone_approves_this_computer_and_its_proofs_check_out() {
    let service = service();
    let verify = Verify::at(&service);
    let kept = Arc::new(Mutex::new(String::new()));
    let keep = kept.clone();
    verify.restore(
        None,
        Box::new(move |pem| *keep.lock().unwrap() = pem.to_owned()),
    );
    let address = Url::parse("https://addon.example/search").unwrap();
    assert_eq!(
        verify.headers(&address).unwrap_err().to_string(),
        NOT_PAIRED
    );

    // A token for a different key is not accepted.
    let claims = |sub: &str, key: &Jwk| {
        let claims = json!({ "sub": sub, "cnf": { "jwk": key } }).to_string();
        format!("h.{}.s", B64.encode(claims))
    };
    let later = now() + 3_600_000;
    assert!(!verify.enrol(|asked| Some((claims("other", &asked.public_key), later))));
    assert!(!verify.paired() && kept.lock().unwrap().is_empty());

    let mut public = Jwk::default();
    assert!(verify.enrol(|asked| {
        let message = "ciel-pair-session/v1\nc";
        assert!(verifies(&asked.public_key, message, &asked.signature));
        public = asked.public_key.clone();
        Some((claims(&asked.child_id, &asked.public_key), later))
    }));

    let [(_, token), (_, proof)] = verify.headers(&address).unwrap();
    let mut parts = proof.splitn(3, '.').skip(1);
    let (at, signature) = (parts.next().unwrap(), parts.next().unwrap());
    let hash = digest(&token);
    let message = format!("ciel-addon-proof/v1\naddon.example\n{at}\n{hash}");
    assert!(verifies(&public, &message, signature));
    let plain = Url::parse("http://addon.example/").unwrap();
    assert!(verify.headers(&plain).is_err());

    // After a restart the kept key checks in by itself.
    let again = Verify::at(&service);
    again.restore(Some(&kept.lock().unwrap()), Box::new(|_| {}));
    assert_eq!(again.headers(&address).unwrap()[0].1, "tok");
}
