//! Signing in to Google for the Drive backup, and where that sign-in is kept.

use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use ciel_core::{backup::drive, presence::new_id};

use crate::online::Online;

// Names with "token" and "secret" in them stay out of backup files.
const TOKEN: &str = "googleDriveToken";
const CLIENT: &str = "googleDriveSecretId";
const CLIENT_SECRET: &str = "googleDriveSecret";
const DEVICE: &str = "driveDevice";

/// The Google "Desktop app" client this build was made with.
fn built() -> Option<(&'static str, &'static str)> {
    let id = option_env!("CIEL_GOOGLE_CLIENT_ID").filter(|id| !id.is_empty())?;
    let secret = option_env!("CIEL_GOOGLE_CLIENT_SECRET").filter(|secret| !secret.is_empty())?;
    Some((id, secret))
}

/// Otherwise the listener types their own.
pub fn built_in() -> bool {
    built().is_some()
}

fn client(online: &Online) -> Result<(String, String)> {
    if let Some((id, secret)) = built() {
        return Ok((id.to_owned(), secret.to_owned()));
    }
    let typed = online.secret(CLIENT).zip(online.secret(CLIENT_SECRET));
    typed.context("Enter your Google client ID and secret first")
}

pub fn signed_in(online: &Online) -> bool {
    online.secret(TOKEN).is_some()
}

/// Opens Google's consent page and waits for the browser to come back from it. `typed` is
/// the client the listener entered, when the build has none.
pub fn sign_in(online: &Online, typed: (&str, &str)) -> Result<()> {
    let (id, secret) = (typed.0.trim(), typed.1.trim());
    if !id.is_empty() && !secret.is_empty() {
        online.keep_secret(CLIENT, id)?;
        online.keep_secret(CLIENT_SECRET, secret)?;
    }
    let (id, secret) = client(online)?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let redirect = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
    let (verifier, state) = (drive::one_time(), drive::one_time());
    ciel_platform::open::link(&drive::consent_url(&id, &redirect, &verifier, &state))?;
    let code = come_back(&listener, &state, Duration::from_secs(180))?;
    let lasting = drive::refresh_token((&id, &secret), &redirect, &code, &verifier)?;
    online.keep_secret(TOKEN, &lasting)
}

/// The code the browser brings back to `listener`.
fn come_back(listener: &TcpListener, state: &str, wait: Duration) -> Result<String> {
    listener.set_nonblocking(true)?;
    let until = Instant::now() + wait;
    while Instant::now() < until {
        let Ok((stream, _)) = listener.accept() else {
            thread::sleep(Duration::from_millis(100));
            continue;
        };
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        let mut reader = BufReader::new(stream);
        let mut asked = String::new();
        if reader.read_line(&mut asked).is_err() {
            continue;
        }
        // The rest is read too, or closing resets the connection under the browser.
        let mut line = String::new();
        while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
            line.clear();
        }
        let code = drive::code_in(&asked, state);
        let _ = write!(
            reader.get_mut(),
            "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nConnection: close\r\n\r\n\
             You can close this tab and go back to Ciel."
        );
        if let Some(code) = code {
            return code;
        }
    }
    bail!("The Google sign-in timed out")
}

/// Forgets the sign-in on this computer. The phone's stays.
pub fn sign_out(online: &Online) -> Result<()> {
    online.keep_secret(TOKEN, "")
}

/// Drive, ready for one job.
pub fn open(online: &Online) -> Result<drive::Drive> {
    let (id, secret) = client(online)?;
    let lasting = online.secret(TOKEN).context("Sign in to Google first")?;
    Ok(drive::Drive {
        root: drive::GOOGLE.to_owned(),
        token: drive::access_token((&id, &secret), &lasting)?,
    })
}

/// The name this computer has in Drive, made once.
pub fn device(online: &Online) -> String {
    let kept = online
        .store()
        .settings
        .get(DEVICE)
        .and_then(|v| v.as_str().map(str::to_owned));
    kept.unwrap_or_else(|| {
        let made = new_id();
        keep_device(online, &made);
        made
    })
}

pub fn keep_device(online: &Online, id: &str) {
    online.keep(DEVICE, id.into());
}

#[cfg(test)]
mod tests {
    use std::{io::Read, net::TcpStream};

    use super::*;

    #[test]
    fn waits_past_other_requests_for_the_code() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let browser = thread::spawn(move || {
            ["/favicon.ico", "/?state=s&code=abc"].map(|path| {
                let mut stream = TcpStream::connect(address).unwrap();
                write!(stream, "GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
                let mut said = String::new();
                stream.read_to_string(&mut said).unwrap();
                said
            })
        });
        let code = come_back(&listener, "s", Duration::from_secs(10)).unwrap();
        assert_eq!(code, "abc");
        assert!(browser.join().unwrap()[1].contains("close this tab"));
    }
}
