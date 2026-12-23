//! Ciel Link: how Ciel on Android and Android TV pair with each other and with a
//! computer. A six-digit code and a P-256 key exchange create a shared key, which signs
//! HTTP calls on the local network and encrypts a WebSocket the computer keeps open to
//! the phone or TV. Away from that network the same signed calls can go through a relay.

pub mod auth;
pub mod http;
pub mod pair;
pub mod relay;
pub mod socket;
#[cfg(test)]
mod tests;

use std::{
    net::{IpAddr, UdpSocket},
    time::Duration,
};

use aes_gcm::{Aes256Gcm, KeyInit, aead::Aead};
use anyhow::{Context, Result, anyhow};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::connect::crypto::KeyPair;

/// Where a device showing a code listens for it, where paired devices call each other, and
/// where a phone or TV takes a computer's WebSocket.
pub const PAIR_PORT: u16 = 47802;
pub const LINK_PORT: u16 = 47801;
pub const SOCKET_PORT: u16 = 47803;
/// What a device advertises while its pairing screen is open, and while it takes WebSockets.
pub const PAIRING_SERVICE: &str = "_cieldev._tcp.local";
pub const SOCKET_SERVICE: &str = "_cielconnect._tcp.local";
/// The same calls go over Bluetooth, to a paired device out of reach of the network. This
/// names the service there: 594d2b9d-86fe-478f-8f35-7d087eecfbdd.
pub const BLUETOOTH_SERVICE: u128 = 0x594d2b9d_86fe_478f_8f35_7d087eecfbdd;
pub const PROTOCOL: u32 = 2;
pub const MAX_DEVICES: usize = 10;

/// A paired device.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    /// The shared key, as hex. Only ever kept sealed.
    pub key: String,
    /// "phone", "tv" or "desktop".
    pub kind: String,
    pub host: Option<String>,
    pub port: u16,
    /// Who it said it is to Ciel Connect, as it paired.
    #[serde(skip)]
    pub connect: Option<Peer>,
}

/// Who a device is to Ciel Connect, told while pairing so that one pairing serves both.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Peer {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub form: String,
}

/// The Connect key two devices that paired over Link keep, made from their Link key.
pub fn connect_key(link: &str) -> [u8; 32] {
    auth::hmac(link, "ciel-connect-v1")
}

/// The Link key two devices that paired over Connect keep, made from that key in base64.
pub fn link_key(connect: &str) -> String {
    hex(&auth::hmac(connect, "ciel-link-v1"))
}

/// This computer, as it names itself to the others.
#[derive(Clone, Debug, Default)]
pub struct Me {
    pub id: String,
    pub name: String,
    pub connect: Option<Peer>,
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).expect("the system's random numbers");
    bytes
}

/// A P-256 public key in DER (SubjectPublicKeyInfo) up to its 65-byte point.
const SPKI: [u8; 26] = [
    0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a,
    0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
];

pub fn public_key(ours: &KeyPair) -> String {
    STANDARD.encode([&SPKI[..], &ours.public].concat())
}

/// The key both sides keep: from our half of the exchange, theirs, the code and both ids.
pub fn shared_key(ours: &KeyPair, theirs: &str, code: &str, ids: [&str; 2]) -> Option<String> {
    let der = STANDARD.decode(theirs.trim()).ok()?;
    let secret = ours.agree(der.get(der.len().checked_sub(65)?..)?)?;
    let mut ids = ids;
    ids.sort_unstable();
    let mut hash = Sha256::new();
    hash.update(b"ciel-link-v2");
    hash.update(secret);
    hash.update(code.trim());
    for id in ids {
        hash.update(id);
    }
    Some(hex(&hash.finalize()))
}

/// A piece of a file a phone sends: base64 of a 12-byte nonce, then the sealed bytes.
pub fn open_piece(key: &str, data: &str) -> Option<Vec<u8>> {
    let secret = Sha256::digest(format!("ciel-link-file-v1:{key}"));
    let cipher = Aes256Gcm::new_from_slice(&secret).ok()?;
    let bytes = STANDARD.decode(data).ok()?;
    let (nonce, sealed) = bytes.split_at_checked(12)?;
    let nonce: [u8; 12] = nonce.try_into().ok()?;
    cipher.decrypt(&nonce.into(), sealed).ok()
}

/// A piece of a file to send, sealed for the device holding `key`.
pub fn seal_piece(key: &str, plain: &[u8]) -> String {
    let secret = Sha256::digest(format!("ciel-link-file-v1:{key}"));
    let cipher = Aes256Gcm::new_from_slice(&secret).expect("a 32-byte key");
    let nonce = random::<12>();
    let sealed = cipher
        .encrypt(&nonce.into(), plain)
        .expect("AES-GCM seals anything short");
    STANDARD.encode([&nonce[..], &sealed].concat())
}

/// Whether an address is on this computer's own network, the only kind Link answers.
pub fn is_local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
    }
}

/// This computer's address on the local network, for a phone to be told.
pub fn local_address() -> Option<IpAddr> {
    // Connecting a UDP socket sends nothing; it only shows which network address would be
    // used.
    ["192.0.2.1:9", "192.168.1.1:9", "10.0.0.1:9"]
        .iter()
        .find_map(|there| {
            let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
            socket.connect(there).ok()?;
            let ip = socket.local_addr().ok()?.ip();
            (is_local(ip) && !ip.is_loopback()).then_some(ip)
        })
}

/// Calls a paired device, signed with the key it shares. `wait` is how long it may take.
pub fn call(
    device: &Device,
    me: &Me,
    path: &str,
    body: Option<&str>,
    wait: Duration,
) -> Result<String> {
    let host = device
        .host
        .as_deref()
        .with_context(|| format!("No address for {} yet", device.name))?;
    let url = format!("http://{host}:{}{path}", device.port);
    let method = if body.is_some() { "POST" } else { "GET" };
    let bytes = body.unwrap_or_default().as_bytes();
    let signed = auth::header(&me.id, &device.key, method, path, bytes);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(4)))
        .timeout_global(Some(wait))
        .http_status_as_error(false)
        // The device is on this network, so never use a proxy.
        .proxy(None)
        .build()
        .into();
    let mut answer = match body {
        Some(body) => agent
            .post(&url)
            .header(auth::HEADER, &signed)
            .header("Content-Type", "application/json")
            .send(body),
        None => agent.get(&url).header(auth::HEADER, &signed).call(),
    }
    .with_context(|| format!("Couldn’t reach {}", device.name))?;
    let status = answer.status().as_u16();
    let text = answer.body_mut().read_to_string().unwrap_or_default();
    match status {
        200..300 => Ok(text),
        401 => Err(anyhow!("{} no longer knows this computer", device.name)),
        _ if text.is_empty() => Err(anyhow!("{} answered {status}", device.name)),
        _ => Err(anyhow!("{}: {text}", device.name)),
    }
}
