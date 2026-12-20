//! Shows on Discord what is playing, through the Discord app on this computer. Discord
//! offers this to every program, so no account or sign-in is involved.

use std::{
    io::{self, Read, Write},
    process,
};

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

/// Ciel, as Discord knows it.
const CIEL: &str = "1582195030787887228";
/// The kinds of message.
const HELLO: u32 = 0;
const MESSAGE: u32 = 1;
const CLOSE: u32 = 2;
const PING: u32 = 3;
const PONG: u32 = 4;
/// Far more than Discord ever sends.
const LONGEST: u32 = 1 << 20;

trait Pipe: Read + Write + Send {}
impl<T: Read + Write + Send> Pipe for T {}

pub struct Discord(Box<dyn Pipe>);

impl Discord {
    /// Fails when the Discord app isn't open.
    pub fn connect() -> Result<Self> {
        // Several Discords can be open, each with the next number.
        let pipe = (0..10).find_map(|number| open(number).ok());
        Self::greet(pipe.context("the Discord app isn’t open")?)
    }

    fn greet(pipe: impl Pipe + 'static) -> Result<Self> {
        let mut discord = Self(Box::new(pipe));
        discord.send(HELLO, &json!({ "v": 1, "client_id": CIEL }))?;
        discord.answer()?;
        Ok(discord)
    }

    /// Replaces what is shown; nothing takes it down.
    pub fn show(&mut self, activity: Option<&Value>) -> Result<()> {
        let about = json!({ "pid": process::id(), "activity": activity });
        let order = json!({ "cmd": "SET_ACTIVITY", "args": about, "nonce": "1" });
        self.send(MESSAGE, &order)?;
        let answer = self.answer()?;
        if answer["evt"] == "ERROR" {
            // Asking again wouldn't change its mind.
            eprintln!("Discord: {}", answer["data"]["message"]);
        }
        Ok(())
    }

    fn send(&mut self, kind: u32, message: &Value) -> Result<()> {
        let text = message.to_string();
        let length = u32::try_from(text.len())?;
        let head = [kind.to_le_bytes(), length.to_le_bytes()].concat();
        self.0.write_all(&[&head, text.as_bytes()].concat())?;
        Ok(self.0.flush()?)
    }

    fn answer(&mut self) -> Result<Value> {
        loop {
            let (mut kind, mut length) = ([0; 4], [0; 4]);
            self.0.read_exact(&mut kind)?;
            self.0.read_exact(&mut length)?;
            let length = u32::from_le_bytes(length);
            if length > LONGEST {
                bail!("Discord sent something unreadable");
            }
            let mut text = vec![0; length as usize];
            self.0.read_exact(&mut text)?;
            let message: Value = serde_json::from_slice(&text)?;
            match u32::from_le_bytes(kind) {
                PING => self.send(PONG, &message)?,
                CLOSE => bail!("Discord hung up: {}", message["message"]),
                _ => return Ok(message),
            }
        }
    }
}

#[cfg(windows)]
fn open(number: u32) -> io::Result<std::fs::File> {
    let name = format!(r"\\.\pipe\discord-ipc-{number}");
    std::fs::File::options().read(true).write(true).open(name)
}

#[cfg(unix)]
fn open(number: u32) -> io::Result<std::os::unix::net::UnixStream> {
    let folder = ["XDG_RUNTIME_DIR", "TMPDIR"]
        .into_iter()
        .find_map(std::env::var_os)
        .unwrap_or_else(|| "/tmp".into());
    let name = std::path::Path::new(&folder).join(format!("discord-ipc-{number}"));
    std::os::unix::net::UnixStream::connect(name)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    /// Says what it was given to say, and keeps what it hears.
    struct Fake(io::Cursor<Vec<u8>>, Arc<Mutex<Vec<u8>>>);

    impl Read for Fake {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            self.0.read(out)
        }
    }

    impl Write for Fake {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.1.lock().unwrap().write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn says(messages: &[(u32, &str)]) -> Vec<u8> {
        let frame = |(kind, text): &(u32, &str)| {
            let length = text.len() as u32;
            [&kind.to_le_bytes(), &length.to_le_bytes(), text.as_bytes()].concat()
        };
        messages.iter().flat_map(frame).collect()
    }

    #[test]
    fn greets_answers_a_ping_and_shows_a_song() {
        let script = says(&[(MESSAGE, "{}"), (PING, r#"{"a":1}"#), (MESSAGE, "{}")]);
        let heard = Arc::default();
        let fake = Fake(io::Cursor::new(script), Arc::clone(&heard));
        let mut discord = Discord::greet(fake).unwrap();
        discord
            .show(Some(&json!({ "details": "Let Down" })))
            .unwrap();
        let heard = heard.lock().unwrap();
        let text = String::from_utf8_lossy(&heard);
        assert!(text.contains(CIEL) && text.contains("Let Down"));
        assert!(text.ends_with(r#"{"a":1}"#), "{text}");
    }

    #[test]
    fn a_hang_up_is_a_fault() {
        let script = says(&[(CLOSE, r#"{"message":"no"}"#)]);
        let fake = Fake(io::Cursor::new(script), Arc::default());
        assert!(Discord::greet(fake).is_err());
    }
}
