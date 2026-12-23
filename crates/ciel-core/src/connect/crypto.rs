//! Ciel Connect's encryption, byte for byte the same as version 2 and the phone app. The
//! shared test vector checks this.
//!
//! Pairing is a P-256 key exchange that shows the same six-digit code on both screens.
//! The pairing key comes from the same secret. Each connection makes one AES-256-GCM key
//! per direction from it. A message is an 8-byte counter, then the encrypted JSON and its
//! tag.

use aes_gcm::{Aes256Gcm, KeyInit, aead::Aead};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use p256::{PublicKey, SecretKey, ecdh::diffie_hellman, elliptic_curve::sec1::ToSec1Point};
use sha2::{Digest, Sha256};

const PAIR_CONTEXT: &[u8] = b"ciel-connect/v1 pair";
const KEY_INFO: &[u8] = b"ciel-connect/v1 key";
const SESSION_INFO: &[u8] = b"ciel-connect/v1 session";
pub const NONCE_BYTES: usize = 16;
const TAG_BYTES: usize = 16;

/// From the operating system: a key or nonce must not be guessable.
fn secure<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).expect("the system's random numbers");
    bytes
}

pub(crate) fn new_secret() -> SecretKey {
    loop {
        if let Ok(secret) = SecretKey::from_slice(&secure::<32>()) {
            return secret;
        }
    }
}

pub fn nonce() -> [u8; NONCE_BYTES] {
    secure()
}

/// An ephemeral P-256 key and its public half, X9.62 uncompressed, 65 bytes.
pub struct KeyPair {
    secret: SecretKey,
    pub public: Vec<u8>,
}

impl KeyPair {
    pub fn generate() -> Self {
        Self::from(new_secret())
    }

    pub(crate) fn from(secret: SecretKey) -> Self {
        let public = secret.public_key().to_sec1_point(false).as_bytes().to_vec();
        Self { secret, public }
    }

    /// The shared X coordinate, 32 bytes.
    pub fn agree(&self, theirs: &[u8]) -> Option<[u8; 32]> {
        if theirs.len() != 65 || theirs[0] != 4 {
            return None;
        }
        let public = PublicKey::from_sec1_bytes(theirs).ok()?;
        let shared = diffie_hellman(self.secret.to_nonzero_scalar(), public.as_affine());
        shared.raw_secret_bytes().as_slice().try_into().ok()
    }
}

pub fn transcript(
    client_id: &str,
    server_id: &str,
    client_nonce: &[u8],
    server_nonce: &[u8],
    client_pub: &[u8],
    server_pub: &[u8],
) -> [u8; 32] {
    let mut hash = Sha256::new();
    for part in [
        PAIR_CONTEXT,
        &[0],
        client_id.as_bytes(),
        &[0],
        server_id.as_bytes(),
        &[0],
    ] {
        hash.update(part);
    }
    for part in [client_nonce, server_nonce, client_pub, server_pub] {
        hash.update(part);
    }
    hash.finalize().into()
}

pub fn pairing_code(shared: &[u8], script: &[u8]) -> String {
    let mut mac = <Hmac<Sha256>>::new_from_slice(shared).expect("HMAC takes any key");
    mac.update(script);
    let mac = mac.finalize().into_bytes();
    let n = u32::from_be_bytes([mac[0], mac[1], mac[2], mac[3]]) & 0x7fff_ffff;
    format!("{:06}", n % 1_000_000)
}

fn hkdf<const N: usize>(ikm: &[u8], salt: &[u8], info: &[u8]) -> [u8; N] {
    let mut out = [0u8; N];
    Hkdf::<Sha256>::new(Some(salt), ikm)
        .expand(info, &mut out)
        .expect("a short key");
    out
}

pub fn pairing_key(shared: &[u8], script: &[u8]) -> [u8; 32] {
    hkdf(shared, script, KEY_INFO)
}

/// The dialler's sending key and the listener's, in that order.
pub fn session_keys(key: &[u8], client_nonce: &[u8], server_nonce: &[u8]) -> ([u8; 32], [u8; 32]) {
    let okm: [u8; 64] = hkdf(key, &[client_nonce, server_nonce].concat(), SESSION_INFO);
    let (send, receive) = okm.split_at(32);
    (
        send.try_into().expect("32"),
        receive.try_into().expect("32"),
    )
}

/// The two directions of one session: sends with a rising counter, and only accepts
/// messages numbered higher than the last.
pub struct Channel {
    send: Aes256Gcm,
    receive: Aes256Gcm,
    sent: u64,
    received: u64,
}

fn iv(counter: u64) -> [u8; 12] {
    let mut iv = [0u8; 12];
    iv[4..].copy_from_slice(&counter.to_be_bytes());
    iv
}

impl Channel {
    pub fn new(send: &[u8; 32], receive: &[u8; 32]) -> Self {
        let cipher = |key: &[u8; 32]| Aes256Gcm::new_from_slice(key).expect("a 32-byte key");
        Self {
            send: cipher(send),
            receive: cipher(receive),
            sent: 0,
            received: 0,
        }
    }

    pub fn seal(&mut self, plain: &[u8]) -> Vec<u8> {
        self.sent += 1;
        let sealed = self
            .send
            .encrypt(&iv(self.sent).into(), plain)
            .expect("AES-GCM seals anything short");
        [&self.sent.to_be_bytes()[..], &sealed].concat()
    }

    /// None for anything forged, damaged or replayed.
    pub fn open(&mut self, frame: &[u8]) -> Option<Vec<u8>> {
        if frame.len() < 8 + TAG_BYTES {
            return None;
        }
        let counter = u64::from_be_bytes(frame[..8].try_into().ok()?);
        if counter <= self.received {
            return None;
        }
        let plain = self
            .receive
            .decrypt(&iv(counter).into(), &frame[8..])
            .ok()?;
        self.received = counter;
        Some(plain)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    fn pair(byte: u8) -> KeyPair {
        KeyPair::from(SecretKey::from_slice(&[byte; 32]).unwrap())
    }

    #[test]
    fn matches_the_ciel_protocol_vector() {
        let (client, server) = (pair(0x11), pair(0x22));
        let client_nonce: Vec<u8> = (0..16).collect();
        let server_nonce: Vec<u8> = (16..32).collect();
        assert_eq!(
            hex(&client.public),
            "040217e617f0b6443928278f96999e69a23a4f2c152bdf6d6cdf66e5b80282d4ed194a7debcb97712d2dda3ca85aa8765a56f45fc758599652f2897c65306e5794"
        );
        let shared = client.agree(&server.public).unwrap();
        assert_eq!(Some(shared), server.agree(&client.public));
        assert_eq!(
            hex(&shared),
            "ccfc261f58193c98ca4ad4a53bbac6f0ee29bc4d48438090446908622ca79af6"
        );

        let script = transcript(
            "pc-1",
            "phone-1",
            &client_nonce,
            &server_nonce,
            &client.public,
            &server.public,
        );
        assert_eq!(
            hex(&script),
            "b21783ebc206df52827386f85a677e1884f4bedb9cd0ff9b5aa77d20eb95064d"
        );
        assert_eq!(pairing_code(&shared, &script), "129673");

        let key = pairing_key(&shared, &script);
        assert_eq!(
            hex(&key),
            "f5eeef228cfb96dbb1270bbbb27018d9e7b120831f7385ebc30337fc6df74cc5"
        );
        let (c2s, s2c) = session_keys(&key, &client_nonce, &server_nonce);
        assert_eq!(
            hex(&c2s),
            "dcca354d5535394d31c8b56e63c44eb2c20468fb294021d21c5a498dad558f05"
        );
        assert_eq!(
            hex(&s2c),
            "6a8e6d6d1ef03c78a884dc88aaa49e75203ae2c7ccfcefe16a998c1a67e10a8e"
        );

        let frame = Channel::new(&c2s, &s2c).seal(br#"{"t":"ready"}"#);
        assert_eq!(
            hex(&frame),
            "00000000000000015bfffbff70e9a0c6d0278c867f9b3386e38f41f9621f2759d981c18f62"
        );
        let mut phone = Channel::new(&s2c, &c2s);
        assert_eq!(
            phone.open(&frame).as_deref(),
            Some(&br#"{"t":"ready"}"#[..])
        );
        assert_eq!(phone.open(&frame), None, "a replay is refused");
    }
}
