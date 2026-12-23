//! The internet relay the phone and TV apps use: this computer keeps a socket to ciel.party,
//! where requests arrive from a paired device that can't reach it directly. Each is signed
//! with the pairing key, but ciel.party can read them.

use std::{
    io::ErrorKind,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    time::{Duration, Instant},
};

use anyhow::Result;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use tungstenite::{Message, client::IntoClientRequest, http::HeaderValue, stream::MaybeTlsStream};

use super::auth;

pub const HOST: &str = "link.ciel.party";
const PING: Duration = Duration::from_secs(25);
/// Nothing heard for this long, not even a ping's answer, means the line is gone.
const SILENT: Duration = Duration::from_secs(70);

/// Holds the line until it drops or `stop` is set, answering with
/// `handle(method, target, signature, body)`. `up` is told once it is open.
pub fn hold(
    id: &str,
    secret: &str,
    stop: &AtomicBool,
    up: impl FnOnce(),
    handle: impl Fn(&str, &str, Option<&str>, &[u8]) -> (u16, String),
) -> Result<()> {
    let mut request = format!("wss://{HOST}/ws?id={id}").into_client_request()?;
    let secret = HeaderValue::from_str(secret)?;
    request.headers_mut().insert("x-relay-secret", secret);
    let (mut socket, _) = tungstenite::connect(request)?;
    // Short reads, so `stop` is seen and pings go out.
    let wait = Some(Duration::from_millis(500));
    match socket.get_ref() {
        MaybeTlsStream::Plain(stream) => stream.set_read_timeout(wait)?,
        MaybeTlsStream::Rustls(stream) => stream.get_ref().set_read_timeout(wait)?,
        _ => {}
    }
    up();
    let (mut heard, mut pinged) = (Instant::now(), Instant::now());
    while !stop.load(Relaxed) && heard.elapsed() < SILENT {
        if pinged.elapsed() >= PING {
            socket.send(Message::Ping(Default::default()))?;
            pinged = Instant::now();
        }
        match socket.read() {
            Ok(Message::Close(_)) => break,
            Ok(message) => {
                heard = Instant::now();
                if let Message::Text(text) = message
                    && let Some(reply) = answer(&text, &handle)
                {
                    socket.send(Message::text(reply))?;
                }
            }
            Err(tungstenite::Error::Io(problem))
                if matches!(problem.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
            {
                socket.flush().ok();
            }
            Err(problem) => return Err(problem.into()),
        }
    }
    socket.close(None).ok();
    Ok(())
}

/// The reply to one relayed request; `None` for anything else.
fn answer(
    text: &str,
    handle: &impl Fn(&str, &str, Option<&str>, &[u8]) -> (u16, String),
) -> Option<String> {
    let asked: Value = serde_json::from_str(text).ok()?;
    let word = |name: &str| asked[name].as_str().unwrap_or_default();
    asked.get("target")?;
    let body = STANDARD.decode(word("body")).ok()?;
    let signature = asked["headers"][auth::HEADER].as_str();
    let (code, text) = handle(word("method"), word("target"), signature, &body);
    Some(json!({ "id": asked["id"], "code": code, "text": text }).to_string())
}

#[cfg(test)]
mod tests {
    use std::{sync::Arc, thread};

    use super::*;
    use crate::link::{hex, random};

    #[test]
    #[ignore = "goes through Ciel's relay"]
    fn a_request_comes_round_through_the_relay() {
        let (id, secret) = (hex(&random::<16>()), hex(&random::<32>()));
        let stop = Arc::new(AtomicBool::new(false));
        let (up, is_up) = std::sync::mpsc::channel();
        let line = {
            let (id, stop) = (id.clone(), stop.clone());
            thread::spawn(move || {
                hold(
                    &id,
                    &secret,
                    &stop,
                    || up.send(()).unwrap(),
                    |method, target, signature, body| {
                        let signature = signature.unwrap_or("unsigned");
                        let body = String::from_utf8_lossy(body);
                        (200, format!("{method} {target} {signature} {body}"))
                    },
                )
            })
        };
        is_up
            .recv_timeout(Duration::from_secs(15))
            .expect("the relay took the line");
        // What the phone app sends when it can't reach the computer directly.
        let answer = ureq::post(format!("https://{HOST}/r/{id}"))
            .header(auth::HEADER, "signed")
            .header("x-method", "POST")
            .header("x-target", "/control")
            .send("{}")
            .unwrap()
            .body_mut()
            .read_to_string()
            .unwrap();
        assert_eq!(answer, "POST /control signed {}");
        stop.store(true, Relaxed);
        line.join().unwrap().unwrap();
    }
}
