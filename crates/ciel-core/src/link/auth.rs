//! The signature on every Link call: an HMAC over the method, path, time, a random value
//! and the body's hash. Old and repeated requests are refused.

use std::collections::VecDeque;

use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256};

use super::{hex, random};
use crate::unix_ms;

pub const HEADER: &str = "x-ciel-auth";
const WINDOW_MS: u64 = 10 * 60_000;
const SEEN_KEPT: usize = 2048;

pub fn hmac(key: &str, text: &str) -> [u8; 32] {
    let mut mac = <Hmac<Sha256>>::new_from_slice(key.as_bytes()).expect("HMAC takes any key");
    mac.update(text.as_bytes());
    mac.finalize().into_bytes().into()
}

/// Compares in constant time, so timing does not reveal how much matched.
pub fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0, |off, (a, b)| off | (a ^ b))
            == 0
}

/// What is signed. `target` is the path with its query, if it has one.
pub(super) fn canonical(method: &str, target: &str, time: u64, nonce: &str, body: &[u8]) -> String {
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut fields: Vec<(String, String)> = url::form_urlencoded::parse(query.as_bytes())
        .into_owned()
        .filter(|(name, _)| !["d", "e", "s"].contains(&name.as_str()))
        .collect();
    fields.sort();
    let fields: Vec<String> = fields.iter().map(|(k, v)| format!("{k}={v}")).collect();
    [
        method.to_uppercase(),
        path.to_owned(),
        fields.join("&"),
        time.to_string(),
        nonce.to_owned(),
        hex(&Sha256::digest(body)),
    ]
    .join("\n")
}

/// The header for a call of ours.
pub fn header(me: &str, key: &str, method: &str, target: &str, body: &[u8]) -> String {
    let (time, nonce) = (unix_ms(), hex(&random::<12>()));
    let mac = hex(&hmac(key, &canonical(method, target, time, &nonce, body)));
    format!("v2 {me} {time} {nonce} {mac}")
}

/// Checks the calls made to us, remembering those seen.
#[derive(Default)]
pub struct Verifier {
    seen: VecDeque<String>,
}

impl Verifier {
    /// The id of the device that signed this, if one we know did, just now, and not before.
    pub fn verify(
        &mut self,
        method: &str,
        target: &str,
        header: Option<&str>,
        body: &[u8],
        key_of: impl Fn(&str) -> Option<String>,
    ) -> Option<String> {
        let parts: Vec<&str> = header?.split(' ').collect();
        let ["v2", id, time, nonce, given] = parts[..] else {
            return None;
        };
        let key = key_of(id)?;
        let time: u64 = time.parse().ok()?;
        if unix_ms().abs_diff(time) > WINDOW_MS {
            return None;
        }
        let expected = hex(&hmac(&key, &canonical(method, target, time, nonce, body)));
        if !same(&expected, given) {
            return None;
        }
        let once = format!("{id}:{nonce}");
        if self.seen.contains(&once) {
            return None;
        }
        self.seen.push_back(once);
        if self.seen.len() > SEEN_KEPT {
            self.seen.pop_front();
        }
        Some(id.to_owned())
    }
}
