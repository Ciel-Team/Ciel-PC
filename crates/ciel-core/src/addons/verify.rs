//! Ciel's device verification, for add-ons and the signature service that require it.
//! This computer signs with its own key, approved by a paired phone, and each request
//! carries the service's token and a short proof for that host.
//!
//! shortcut: the token is not saved, so a restart checks in again. There is no field for
//! a pairing code, which version 2 did not have either.

use std::{
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow, bail};
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD as B64};
use p256::{
    SecretKey,
    ecdsa::{Signature, SigningKey, signature::Signer},
    elliptic_curve::sec1::ToSec1Point,
    pkcs8::{DecodePrivateKey, EncodePrivateKey, LineEnding},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use ureq::Agent;
use url::Url;

use crate::connect::crypto::new_secret;

const SERVICE: &str = "https://addon-auth.ciel.party";
/// Refresh this long before expiry, so a request never carries a token about to expire.
const EARLY_MS: i64 = 5 * 60_000;
/// How long to wait after being refused; asking sooner gets the same answer.
const REFUSED: Duration = Duration::from_secs(15 * 60);
/// After a network failure or a busy service.
const AGAIN: Duration = Duration::from_secs(30);
const NOT_PAIRED: &str = "Connect an authorized Ciel phone to use protected addons";

/// The public half of this computer's key.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Jwk {
    pub kty: String,
    pub crv: String,
    pub x: String,
    pub y: String,
}

/// What a paired phone is asked to approve.
pub struct Enrolment {
    pub challenge: String,
    pub public_key: Jwk,
    pub signature: String,
    pub child_id: String,
}

/// Told a new key to keep, sealed.
pub type Keep = Box<dyn Fn(&str) + Send + Sync>;

struct Token {
    text: String,
    expires: i64,
    hash: String,
}

impl Token {
    fn new(text: String, expires: i64) -> Self {
        let hash = digest(&text);
        Self {
            text,
            expires,
            hash,
        }
    }
}

#[derive(Default)]
struct Held {
    key: Option<SecretKey>,
    token: Option<Token>,
    /// The service's clock less this one's.
    ahead: i64,
    refused: Option<(String, Instant)>,
}

/// Why the service gave nothing, and how long to leave it alone.
struct Refused {
    why: String,
    wait: Duration,
    /// It turned this computer down, so its key is no more use.
    out: bool,
}

pub struct Verify {
    service: String,
    agent: Agent,
    held: Mutex<Held>,
    enrolling: Mutex<()>,
    keep: OnceLock<Keep>,
}

impl Default for Verify {
    fn default() -> Self {
        let service = std::env::var("CIEL_PAIR_AUTH_URL").unwrap_or_else(|_| SERVICE.to_owned());
        Self::at(&service)
    }
}

impl Verify {
    fn at(service: &str) -> Self {
        let agent = Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .http_status_as_error(false);
        Self {
            service: service.trim().trim_end_matches('/').to_owned(),
            agent: agent.build().into(),
            held: Mutex::default(),
            enrolling: Mutex::default(),
            keep: OnceLock::new(),
        }
    }

    /// The key kept from before (PKCS#8), and where to keep a new one.
    pub fn restore(&self, pem: Option<&str>, keep: Keep) {
        let _ = self.keep.set(keep);
        self.lock().key = pem.and_then(|pem| SecretKey::from_pkcs8_pem(pem).ok());
    }

    pub fn paired(&self) -> bool {
        self.lock().key.is_some()
    }

    /// Forgets a token an add-on turned down, so the next request asks for another.
    pub fn expire(&self) {
        self.lock().token = None;
    }

    /// The two headers for one request. HTTPS only, or this computer: over plain HTTP
    /// anyone on the network could send them again.
    pub fn headers(&self, address: &Url) -> Result<[(&'static str, String); 2]> {
        let host = address.host_str().unwrap_or_default();
        let host = host
            .trim_matches(['[', ']'])
            .trim_end_matches('.')
            .to_lowercase();
        let here = matches!(&*host, "localhost" | "127.0.0.1" | "::1");
        if address.scheme() != "https" && !here {
            bail!("This addon asks for Ciel verification but isn’t using HTTPS");
        }
        let mut held = self.lock();
        let good = held.token.as_ref();
        if !good.is_some_and(|token| token.expires - EARLY_MS > now()) {
            self.check_in(&mut held)?;
        }
        let (Some(token), Some(key)) = (&held.token, &held.key) else {
            bail!(NOT_PAIRED);
        };
        let at = now() + held.ahead;
        let message = format!("ciel-addon-proof/v1\n{host}\n{at}\n{}", token.hash);
        Ok([
            ("X-Ciel-Token", token.text.clone()),
            ("X-Ciel-Proof", format!("v1.{at}.{}", sign(key, &message))),
        ])
    }

    fn check_in(&self, held: &mut Held) -> Result<()> {
        if let Some((why, until)) = &held.refused
            && *until > Instant::now()
        {
            bail!("{why}");
        }
        let key = held.key.clone().context(NOT_PAIRED)?;
        let asked = self.challenge().and_then(|(challenge, ahead)| {
            let body = json!({
                "challenge": challenge,
                "publicKey": jwk(&key),
                "signature": session_signature(&key, &challenge),
            });
            let answer = self.service("/v1/session", Some(body))?;
            let text = answer["token"].as_str().ok_or_else(unreadable)?;
            let expires = answer["expiresAt"].as_f64().ok_or_else(unreadable)?;
            Ok((Token::new(text.to_owned(), expires as i64), ahead))
        });
        match asked {
            Ok((token, ahead)) => {
                (held.token, held.ahead, held.refused) = (Some(token), ahead, None);
                Ok(())
            }
            Err(refused) => {
                // The old key stays on disk until a phone's next approval replaces it.
                if refused.out {
                    held.key = None;
                }
                held.refused = Some((refused.why.clone(), Instant::now() + refused.wait));
                Err(anyhow!(refused.why))
            }
        }
    }

    /// Asks a paired phone to approve this computer's key; true if it did. `ask` sends
    /// the request and returns the phone's token and its expiry.
    pub fn enrol(&self, ask: impl FnOnce(Enrolment) -> Option<(String, i64)>) -> bool {
        let Ok(_one) = self.enrolling.try_lock() else {
            return false;
        };
        if self.paired() {
            return false;
        }
        let key = new_secret();
        let public_key = jwk(&key);
        let Ok((challenge, ahead)) = self.challenge() else {
            return false;
        };
        // The phone identifies the key by a hash of exactly this text.
        let child_id = digest(&format!(
            r#"{{"kty":"EC","crv":"P-256","x":"{}","y":"{}"}}"#,
            public_key.x, public_key.y
        ));
        let Some((token, expires)) = ask(Enrolment {
            signature: session_signature(&key, &challenge),
            challenge,
            public_key: public_key.clone(),
            child_id: child_id.clone(),
        }) else {
            return false;
        };
        if expires <= now() || !approves(&token, &child_id, &public_key) {
            return false;
        }
        let Ok(pem) = key.to_pkcs8_pem(LineEnding::LF) else {
            return false;
        };
        let mut held = self.lock();
        held.key = Some(key);
        held.token = Some(Token::new(token, expires));
        (held.ahead, held.refused) = (ahead, None);
        drop(held);
        if let Some(keep) = self.keep.get() {
            keep(&pem);
        }
        true
    }

    /// A fresh challenge, and how far the service's clock is ahead.
    fn challenge(&self) -> Result<(String, i64), Refused> {
        let started = now();
        let answer = self.service("/v1/challenge", None)?;
        let theirs = answer["serverTime"].as_f64();
        let ahead = theirs.map_or(0, |time| time as i64 - (started + now()) / 2);
        let challenge = answer["challenge"].as_str().ok_or_else(unreadable)?;
        Ok((challenge.to_owned(), ahead))
    }

    fn service(&self, path: &str, body: Option<Value>) -> Result<Value, Refused> {
        let address = format!("{}{path}", self.service);
        let answer = match body {
            Some(body) => self.agent.post(&address).send_json(body),
            None => self.agent.get(&address).call(),
        };
        let mut answer = answer.map_err(|_| unreadable())?;
        let status = answer.status().as_u16();
        let said: Option<Value> = answer.body_mut().read_json().ok();
        match status {
            200..=299 => said.ok_or_else(unreadable),
            429 | 500.. => Err(unreadable()),
            status => {
                let said = said.unwrap_or_default();
                let why = match (status, said["message"].as_str()) {
                    (404, _) => {
                        "Ciel’s addon verification service doesn’t support the desktop app yet"
                            .to_owned()
                    }
                    (_, Some(message)) => format!("Ciel couldn’t verify this computer: {message}"),
                    _ => format!("Ciel couldn’t verify this computer: HTTP {status}"),
                };
                let old = said["error"] == "outdated_app";
                Err(Refused {
                    why,
                    wait: if old { AGAIN } else { REFUSED },
                    out: path == "/v1/session",
                })
            }
        }
    }

    fn lock(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn unreadable() -> Refused {
    Refused {
        why: "Couldn’t reach Ciel’s addon verification service".to_owned(),
        wait: AGAIN,
        out: false,
    }
}

fn now() -> i64 {
    crate::unix_ms() as i64
}

fn digest(text: &str) -> String {
    B64.encode(Sha256::digest(text.as_bytes()))
}

/// ECDSA with SHA-256, as the two numbers joined together.
fn sign(key: &SecretKey, message: &str) -> String {
    let signature: Signature = SigningKey::from(key).sign(message.as_bytes());
    B64.encode(signature.to_bytes())
}

fn session_signature(key: &SecretKey, challenge: &str) -> String {
    sign(key, &format!("ciel-pair-session/v1\n{challenge}"))
}

fn jwk(key: &SecretKey) -> Jwk {
    let point = key.public_key().to_sec1_point(false);
    let (x, y) = point.as_bytes()[1..].split_at(32);
    Jwk {
        kty: "EC".to_owned(),
        crv: "P-256".to_owned(),
        x: B64.encode(x),
        y: B64.encode(y),
    }
}

/// Whether the phone's token is for this computer's key and no other.
fn approves(token: &str, child_id: &str, key: &Jwk) -> bool {
    let claims = token
        .split('.')
        .nth(1)
        .and_then(|part| B64.decode(part).ok());
    let claims: Option<Value> = claims.and_then(|bytes| serde_json::from_slice(&bytes).ok());
    claims.is_some_and(|claims| {
        let theirs = serde_json::from_value::<Jwk>(claims["cnf"]["jwk"].clone());
        claims["sub"] == child_id && theirs.is_ok_and(|theirs| theirs == *key)
    })
}

#[cfg(test)]
#[path = "verify_tests.rs"]
mod tests;
