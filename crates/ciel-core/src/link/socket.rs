//! The connection this computer keeps open to a phone or TV, so the device can send
//! requests to this computer without connecting to it.

use std::{
    io::ErrorKind,
    net::{TcpStream, ToSocketAddrs},
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    time::Duration,
};

use anyhow::{Context, Result, anyhow, bail};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use tungstenite::{Message, WebSocket};

use super::{Device, Me, SOCKET_PORT, auth, hex, random};
use crate::connect::crypto::Channel;

/// The largest body a request over the line may carry.
const MOST: usize = 4_000_000;

fn key(key: &str, way: &str, script: &str) -> [u8; 32] {
    auth::hmac(key, &format!("{way}|{script}"))
}

fn next_text(socket: &mut WebSocket<TcpStream>) -> Result<Value> {
    match socket.read()? {
        Message::Text(text) => Ok(serde_json::from_str(&text)?),
        other => bail!("expected a greeting, got {other:?}"),
    }
}

/// Greets the device and proves each to the other that it holds the pairing key.
fn greet(socket: &mut WebSocket<TcpStream>, device: &Device, me: &Me) -> Result<Channel> {
    let ours = hex(&random::<16>());
    let hello = json!({ "t": "hello", "id": me.id, "nonce": ours });
    socket.send(Message::text(hello.to_string()))?;
    let reply = next_text(socket)?;
    let theirs = reply["nonce"].as_str().context("no nonce")?;
    let script = format!("ciel-connect-v1|{}|{}|{ours}|{theirs}", me.id, device.id);
    let proof = |role: &str| hex(&auth::hmac(&device.key, &format!("{role}|{script}")));
    if !auth::same(
        reply["proof"].as_str().unwrap_or_default(),
        &proof("server"),
    ) {
        bail!("{} doesn't hold our key", device.name);
    }
    let ready = json!({ "t": "ready", "proof": proof("client") });
    socket.send(Message::text(ready.to_string()))?;
    Ok(Channel::new(
        &key(&device.key, "c2s", &script),
        &key(&device.key, "s2c", &script),
    ))
}

/// Holds the line until it drops or `stop` is set, answering what the device asks with
/// `handle(method, path, signature, body)`. `up` is told once it is open.
pub fn hold(
    device: &Device,
    me: &Me,
    stop: &AtomicBool,
    up: impl FnOnce(),
    handle: impl Fn(&str, &str, Option<&str>, &[u8]) -> (u16, String),
) -> Result<()> {
    let host = device.host.as_deref().context("no address")?;
    let address = (host, SOCKET_PORT)
        .to_socket_addrs()?
        .next()
        .ok_or_else(|| anyhow!("no address for {host}"))?;
    let tcp = TcpStream::connect_timeout(&address, Duration::from_secs(4))?;
    tcp.set_read_timeout(Some(Duration::from_secs(6)))?;
    tcp.set_write_timeout(Some(Duration::from_secs(6)))?;
    let url = format!("ws://{host}:{SOCKET_PORT}/connect");
    let (mut socket, _) = tungstenite::client(url, tcp).map_err(|problem| anyhow!("{problem}"))?;
    let mut channel = greet(&mut socket, device, me)?;
    // Short reads from here, so `stop` is seen.
    socket
        .get_ref()
        .set_read_timeout(Some(Duration::from_millis(500)))?;
    up();
    while !stop.load(Relaxed) {
        let frame = match socket.read() {
            Ok(Message::Binary(frame)) => frame,
            Ok(Message::Close(_)) => break,
            Ok(_) => continue,
            Err(tungstenite::Error::Io(problem))
                if matches!(problem.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
            {
                socket.flush().ok();
                continue;
            }
            Err(problem) => return Err(problem.into()),
        };
        let plain = channel
            .open(&frame)
            .context("a frame that isn't the device's")?;
        let Ok(asked) = serde_json::from_slice::<Value>(&plain) else {
            continue;
        };
        if asked["t"] != "req" {
            continue;
        }
        let word = |name: &str| asked[name].as_str().unwrap_or_default().to_owned();
        let body = STANDARD.decode(word("body")).unwrap_or_default();
        let (status, text) = match body.len() <= MOST {
            true => handle(
                &word("method"),
                &word("path"),
                asked["auth"].as_str(),
                &body,
            ),
            false => (400, "Invalid request".to_owned()),
        };
        let reply = json!({ "t": "res", "id": word("id"), "status": status, "text": text });
        let sealed = channel.seal(reply.to_string().as_bytes());
        socket.send(Message::binary(sealed))?;
    }
    socket.close(None).ok();
    Ok(())
}
