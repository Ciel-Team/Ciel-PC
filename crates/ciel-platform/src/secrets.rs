//! Secrets only this user account can read. Windows encrypts them the same way version 2
//! did, so each app can open what the other saved. macOS keeps the key in the Keychain;
//! Linux in the desktop keyring (Secret Service).

use std::path::Path;

use aes_gcm::{
    Aes256Gcm, KeyInit,
    aead::{Aead, Generate, Key, Nonce},
};
use anyhow::{Context, Result, anyhow};
use base64::{Engine, prelude::BASE64_STANDARD};

#[cfg(windows)]
const KEY_MARK: &[u8] = b"DPAPI";
const VALUE_MARK: &[u8] = b"v10";
const NONCE: usize = 12;

pub struct Secrets(Aes256Gcm);

impl Secrets {
    pub fn open(profile: &Path) -> Result<Self> {
        let key = key(profile)?;
        let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| anyhow!("the key is damaged"))?;
        Ok(Self(cipher))
    }

    pub fn seal(&self, text: &str) -> Result<String> {
        let nonce = Nonce::<Aes256Gcm>::generate();
        let sealed = self
            .0
            .encrypt(&nonce, text.as_bytes())
            .map_err(|_| anyhow!("could not seal a secret"))?;
        Ok(BASE64_STANDARD.encode([VALUE_MARK, &nonce, &sealed].concat()))
    }

    pub fn unseal(&self, sealed: &str) -> Result<String> {
        let bytes = BASE64_STANDARD.decode(sealed)?;
        let bytes = bytes
            .strip_prefix(VALUE_MARK)
            .context("not a secret of Ciel's")?;
        let (nonce, sealed) = bytes
            .split_at_checked(NONCE)
            .context("a secret is cut short")?;
        let nonce = Nonce::<Aes256Gcm>::try_from(nonce)?;
        let text = self
            .0
            .decrypt(&nonce, sealed)
            .map_err(|_| anyhow!("a secret is damaged, or was sealed with another key"))?;
        Ok(String::from_utf8(text)?)
    }
}

/// On Windows the key lives in the profile's `Local State`, itself sealed by Windows.
#[cfg(windows)]
fn key(profile: &Path) -> Result<Vec<u8>> {
    use ciel_core::store::{JsonFile, Layout};
    use serde_json::json;

    let mut state = JsonFile::open(profile.join("Local State"), Layout::Compact)?;
    let mut section = state.get("os_crypt").cloned().unwrap_or_else(|| json!({}));
    let key = match section["encrypted_key"].as_str() {
        Some(sealed) => {
            let sealed = BASE64_STANDARD.decode(sealed)?;
            let sealed = sealed.strip_prefix(KEY_MARK).context("not a Windows key")?;
            windows(sealed, false).context("this Windows account did not make the key")?
        }
        None => {
            let key = Key::<Aes256Gcm>::generate().to_vec();
            let sealed = [KEY_MARK, &windows(&key, true)?].concat();
            section["encrypted_key"] = json!(BASE64_STANDARD.encode(sealed));
            state.set("os_crypt", section);
            state.save()?;
            key
        }
    };
    Ok(key)
}

/// On a Mac the key lives in the login Keychain, one for each profile.
#[cfg(target_os = "macos")]
fn key(profile: &Path) -> Result<Vec<u8>> {
    use security_framework::passwords::{get_generic_password, set_generic_password};

    const SERVICE: &str = "Ciel Secrets";
    /// The Keychain's "no such item". Only then is a new key made; an existing key it
    /// refused to give is never replaced.
    const NOT_THERE: i32 = -25300;
    let account = profile.to_string_lossy();
    match get_generic_password(SERVICE, &account) {
        Ok(key) => Ok(key),
        Err(problem) if problem.code() == NOT_THERE => {
            let key = Key::<Aes256Gcm>::generate().to_vec();
            set_generic_password(SERVICE, &account, &key)?;
            Ok(key)
        }
        Err(problem) => Err(anyhow!("the Keychain refused the key: {problem}")),
    }
}

/// On Linux the key lives in the desktop's keyring, one for each profile.
#[cfg(target_os = "linux")]
fn key(profile: &Path) -> Result<Vec<u8>> {
    let account = profile.to_string_lossy();
    let entry =
        keyring::Entry::new("Ciel Secrets", &account).context("there is no keyring here")?;
    match entry.get_secret() {
        Ok(key) => Ok(key),
        // Make a new key only when there is none, never over one the keyring refused to
        // give.
        Err(keyring::Error::NoEntry) => {
            let key = Key::<Aes256Gcm>::generate().to_vec();
            entry
                .set_secret(&key)
                .context("the keyring won’t keep a key")?;
            Ok(key)
        }
        Err(problem) => Err(anyhow!("the keyring refused the key: {problem}")),
    }
}

/// Asks Windows to seal or unseal bytes for the signed-in account.
#[cfg(windows)]
fn windows(bytes: &[u8], seal: bool) -> Result<Vec<u8>> {
    use std::ptr;

    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
        },
    };
    let given = CRYPT_INTEGER_BLOB {
        cbData: bytes.len().try_into()?,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut made = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };
    let (none, flags) = (ptr::null(), CRYPTPROTECT_UI_FORBIDDEN);
    // SAFETY: `given` borrows `bytes` for the call, which only reads it. On success Windows
    // fills `made` with memory it allocated, which is copied and then freed exactly once.
    unsafe {
        let done = if seal {
            CryptProtectData(
                &given,
                none,
                none.cast(),
                none.cast(),
                none.cast(),
                flags,
                &mut made,
            )
        } else {
            CryptUnprotectData(
                &given,
                ptr::null_mut(),
                none.cast(),
                none.cast(),
                none.cast(),
                flags,
                &mut made,
            )
        };
        anyhow::ensure!(
            done != 0,
            "Windows refused: {}",
            std::io::Error::last_os_error()
        );
        let bytes = std::slice::from_raw_parts(made.pbData, made.cbData as usize).to_vec();
        LocalFree(made.pbData.cast());
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use std::{env, fs, path::PathBuf};

    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder = env::temp_dir().join(format!("ciel-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn secrets_survive_a_restart_and_nothing_else_opens_them() {
        // A build server has no desktop keyring to keep the key in.
        #[cfg(target_os = "linux")]
        if keyring::Entry::store_status().is_err() {
            return;
        }
        let (mine, other) = (folder("mine"), folder("other"));
        let sealed = Secrets::open(&mine).unwrap().seal("secret 🎧").unwrap();
        let reopened = Secrets::open(&mine).unwrap();
        assert_eq!(reopened.unseal(&sealed).unwrap(), "secret 🎧");
        assert_ne!(reopened.seal("secret 🎧").unwrap(), sealed);
        assert!(Secrets::open(&other).unwrap().unseal(&sealed).is_err());
        for bad in ["", "djEw", "bm90IG91cnM=", "!"] {
            assert!(reopened.unseal(bad).is_err(), "{bad}");
        }
        fs::remove_dir_all(mine).unwrap();
        fs::remove_dir_all(other).unwrap();
    }
}
