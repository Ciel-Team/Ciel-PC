//! The three services: where each sign-in starts, and how to tell it worked.
//! Nothing here prints or stores a cookie, a token, a name or an address.

use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Result, bail};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};

const MUSIC: &str = "https://music.youtube.com";
const MUSIC_VERSION: &str = "1.20251006.03.00";
/// Any one of these can sign a YouTube request, in the order Google prefers.
const SIGNING_COOKIES: [&str; 3] = ["SAPISID", "__Secure-3PAPISID", "__Secure-1PAPISID"];

#[derive(Clone, Copy, PartialEq)]
pub enum Service {
    Google,
    Spotify,
    Discord,
}

pub type Cookies = Vec<(String, String)>;

impl Service {
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "google" => Some(Self::Google),
            "spotify" => Some(Self::Spotify),
            "discord" => Some(Self::Discord),
            _ => None,
        }
    }

    pub fn start(self) -> &'static str {
        match self {
            Self::Google => {
                "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fmusic.youtube.com%2F"
            }
            Self::Spotify => {
                "https://accounts.spotify.com/login?continue=https%3A%2F%2Fopen.spotify.com%2F"
            }
            Self::Discord => "https://discord.com/app",
        }
    }

    /// The service's own pages, where a finished sign-in lands.
    pub fn home(self) -> &'static str {
        match self {
            Self::Google => MUSIC,
            Self::Spotify => "https://open.spotify.com",
            Self::Discord => "https://discord.com",
        }
    }

    pub fn landed(self, url: &str) -> bool {
        url == self.home() || url.starts_with(&format!("{}/", self.home()))
    }
}

fn cookie<'a>(cookies: &'a Cookies, name: &str) -> Option<&'a str> {
    cookies
        .iter()
        .find(|(n, v)| n == name && !v.is_empty())
        .map(|(_, v)| v.as_str())
}

/// `None` while the sign-in isn't finished; otherwise what the proof found.
pub fn prove_google(cookies: &Cookies) -> Result<Option<String>> {
    let Some(secret) = SIGNING_COOKIES
        .iter()
        .find_map(|name| cookie(cookies, name))
    else {
        return Ok(None);
    };
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let jar: Vec<String> = cookies.iter().map(|(n, v)| format!("{n}={v}")).collect();
    let answer: Value = ureq::post(format!(
        "{MUSIC}/youtubei/v1/account/account_menu?prettyPrint=false"
    ))
    .header("Authorization", signature(now, secret, MUSIC))
    .header("Cookie", jar.join("; "))
    .header("Origin", MUSIC)
    .header("X-Origin", MUSIC)
    .header("X-Goog-AuthUser", "0")
    .header("X-Youtube-Client-Name", "67")
    .header("X-Youtube-Client-Version", MUSIC_VERSION)
    .send_json(json!({ "context": { "client": {
        "clientName": "WEB_REMIX", "clientVersion": MUSIC_VERSION, "hl": "en", "gl": "US",
    }}}))?
    .body_mut()
    .read_json()?;
    if !answer
        .to_string()
        .contains("\"activeAccountHeaderRenderer\"")
    {
        bail!("YouTube Music answered, but as if signed out");
    }
    Ok(Some("YouTube Music accepted a signed request".into()))
}

pub fn prove_spotify(cookies: &Cookies) -> Option<String> {
    cookie(cookies, "sp_dc").map(|_| "Spotify left its session cookie".into())
}

/// Runs inside Discord's page and reports only whether the account was recognised,
/// so the token never leaves that window. Discord hides `localStorage` from its own
/// page, but a fresh frame still sees it.
pub const DISCORD_CHECK: &str = r#"(async () => {
  const frame = document.createElement('iframe');
  frame.style.display = 'none';
  document.body.appendChild(frame);
  const token = JSON.parse(frame.contentWindow.localStorage.getItem('token') ?? 'null');
  frame.remove();
  if (!token) return;
  const answer = await fetch('/api/v9/users/@me', { headers: { Authorization: token } });
  window.ipc.postMessage(String(answer.status));
})().catch(() => {})"#;

/// Google's request signature, as today's app makes it.
fn signature(seconds: u64, secret: &str, origin: &str) -> String {
    let digest = Sha1::digest(format!("{seconds} {secret} {origin}"));
    let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("SAPISIDHASH {seconds}_{hex}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_like_todays_app() {
        // sha1("1 secret https://music.youtube.com"), from Node's crypto.
        let expected = "SAPISIDHASH 1_5c1a23f2fa849fc88036fde98c6984531df9cbc9";
        assert_eq!(signature(1, "secret", MUSIC), expected);
    }

    #[test]
    fn only_the_real_site_counts_as_landed() {
        assert!(Service::Google.landed("https://music.youtube.com/"));
        assert!(!Service::Google.landed("https://music.youtube.com.evil.test/"));
        assert!(!Service::Spotify.landed("https://accounts.spotify.com/login"));
    }
}
