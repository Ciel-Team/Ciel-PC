//! Pairing: one device shows a six-digit code and the other sends it back with its half
//! of a key exchange. Either side can be the computer.

use std::{net::IpAddr, time::Duration};

use anyhow::{Result, anyhow, bail};
use serde_json::{Value, json};

use super::{
    Device, LINK_PORT, Me, PROTOCOL, Peer, auth, is_local, public_key, random, shared_key,
};
use crate::connect::crypto::KeyPair;

pub fn new_code() -> String {
    let number = u32::from_le_bytes(random::<4>()) % 900_000 + 100_000;
    number.to_string()
}

/// What a device asking who we are is told.
pub fn hello(me: &Me) -> String {
    json!({ "id": me.id, "name": me.name, "kind": "desktop", "protocol": PROTOCOL }).to_string()
}

fn text<'a>(body: &'a Value, name: &str) -> Option<&'a str> {
    body[name].as_str().filter(|text| !text.is_empty())
}

/// Who the other side is to Connect, if it says.
fn connect(body: &Value) -> Option<Peer> {
    let peer: Peer = serde_json::from_value(body["connect"].clone()).ok()?;
    Some(peer).filter(|peer| !peer.id.is_empty())
}

fn port(body: &Value) -> u16 {
    let given = body["port"]
        .as_u64()
        .and_then(|port| u16::try_from(port).ok());
    given.filter(|port| *port != 0).unwrap_or(LINK_PORT)
}

/// Sends the code shown on the device at `host:port`; `ours` is the port it can call us on.
pub fn pair_with(me: &Me, host: &str, at: u16, code: &str, ours: u16) -> Result<Device> {
    let pair = KeyPair::generate();
    let code = code.trim();
    let payload = json!({
        "code": code, "phoneId": me.id, "phoneName": me.name, "kind": "desktop",
        "port": ours, "pub": public_key(&pair), "protocol": PROTOCOL, "connect": me.connect,
    });
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(8)))
        .http_status_as_error(false)
        .proxy(None)
        .build()
        .into();
    let mut answer = agent
        .post(format!("http://{host}:{at}/pair"))
        .header("Content-Type", "application/json")
        .send(payload.to_string())
        .map_err(|_| anyhow!("No device answered at {host}:{at}."))?;
    match answer.status().as_u16() {
        200 => {}
        403 => bail!("That code didn’t match. Check the other screen and try again."),
        426 => bail!("The other device runs an older Ciel. Update it, then try again."),
        409 => bail!("The other device isn’t pairing, or has all the devices it takes."),
        status => bail!("Couldn’t pair (error {status})."),
    }
    let reply: Value = serde_json::from_str(&answer.body_mut().read_to_string()?)?;
    let (Some(id), Some(theirs)) = (text(&reply, "tvId"), text(&reply, "pub")) else {
        bail!("Couldn’t pair with that device.");
    };
    let key = shared_key(&pair, theirs, code, [&me.id, id])
        .ok_or_else(|| anyhow!("Couldn’t pair with that device."))?;
    Ok(Device {
        id: id.to_owned(),
        name: text(&reply, "tvName").unwrap_or("Device").to_owned(),
        key,
        // The TV says "tv" here; an older one says nothing.
        kind: text(&reply, "kind").unwrap_or("tv").to_owned(),
        host: Some(host.to_owned()),
        port: port(&reply),
        connect: connect(&reply),
    })
}

/// Answers a device sending a code while ours is shown: the status, the reply, and the
/// device when the code was right. `full` refuses one not already paired.
pub fn answer(
    me: &Me,
    code: &str,
    body: &[u8],
    from: IpAddr,
    ours: u16,
    full: impl Fn(&str) -> bool,
) -> (u16, String, Option<Device>) {
    let refused = |status: u16, why: &str| (status, why.to_owned(), None);
    let Ok(body) = serde_json::from_slice::<Value>(body) else {
        return refused(400, "");
    };
    let given = body["code"].as_str().unwrap_or_default().trim();
    if !auth::same(given, code) {
        return refused(403, "wrong code");
    }
    let Some(id) = text(&body, "phoneId") else {
        return refused(400, "");
    };
    let Some(theirs) = text(&body, "pub") else {
        return refused(426, "update Ciel on the other device");
    };
    if full(id) {
        return refused(409, "full");
    }
    let pair = KeyPair::generate();
    let Some(key) = shared_key(&pair, theirs, code, [id, &me.id]) else {
        return refused(400, "");
    };
    let device = Device {
        id: id.to_owned(),
        name: text(&body, "phoneName").unwrap_or("Device").to_owned(),
        key,
        kind: text(&body, "kind").unwrap_or("phone").to_owned(),
        host: is_local(from).then(|| from.to_string()),
        port: port(&body),
        connect: connect(&body),
    };
    let reply = json!({
        "tvId": me.id, "tvName": me.name, "kind": "desktop", "port": ours,
        "pub": public_key(&pair), "connect": me.connect,
    });
    (200, reply.to_string(), Some(device))
}
