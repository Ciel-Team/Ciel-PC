//! One running Ciel per person: a second launch hands its arguments to the first.

use std::{
    io::{Read, Write},
    time::Duration,
};

use anyhow::{Context, Result, ensure};
use interprocess::local_socket::{
    GenericNamespaced, Listener, ListenerOptions, Name, Stream, ToNsName, prelude::*,
};

/// Far more than any link needs, so nothing can fill Ciel's memory through here.
const LONGEST_MESSAGE: u32 = 64 * 1024;
const RECEIVED: u8 = 1;

pub enum Copy {
    First(Waiting),
    /// Another copy is open and has been given the arguments.
    Second,
}

pub struct Waiting(Listener);

/// The socket the open copy listens on.
fn socket(app_id: &str) -> Result<Name<'static>> {
    let person = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_default();
    Ok(format!("{app_id}.{person}").to_ns_name::<GenericNamespaced>()?)
}

/// Waits, a few seconds at most, for a copy that is closing to let go.
pub fn wait_until_closed(app_id: &str) -> Result<()> {
    let name = socket(app_id)?;
    for _ in 0..50 {
        if Stream::connect(name.clone()).is_err() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    anyhow::bail!("Ciel is still open");
}

pub fn open(app_id: &str, args: &[String]) -> Result<Copy> {
    let name = socket(app_id)?;
    if let Ok(mut first) = Stream::connect(name.clone()) {
        #[cfg(windows)]
        crate::windows::let_others_come_forward();
        hand_over(&mut first, &args.join("\n")).context("Ciel is open but did not answer")?;
        return Ok(Copy::Second);
    }
    let listener = ListenerOptions::new()
        .name(name)
        .try_overwrite(true)
        .create_sync()
        .context("could not tell whether Ciel is already open")?;
    Ok(Copy::First(Waiting(listener)))
}

/// Waits until the message has arrived: Windows drops one whose sender has already left.
fn hand_over(first: &mut Stream, message: &str) -> Result<()> {
    first.write_all(&u32::try_from(message.len())?.to_le_bytes())?;
    first.write_all(message.as_bytes())?;
    first.read_exact(&mut [0])?;
    Ok(())
}

fn receive(mut second: Stream) -> Result<String> {
    // Windows has no such limit, and there a sender that stops also hangs up.
    let _ = second.set_recv_timeout(Some(Duration::from_secs(2)));
    let mut length = [0; 4];
    second.read_exact(&mut length)?;
    let length = u32::from_le_bytes(length);
    ensure!(length <= LONGEST_MESSAGE, "it is too long");
    let mut message = vec![0; length as usize];
    second.read_exact(&mut message)?;
    second.write_all(&[RECEIVED])?;
    Ok(String::from_utf8(message)?)
}

impl Waiting {
    /// Calls `launched` with the arguments of every later launch, on a thread of its own.
    pub fn listen(self, launched: impl Fn(Vec<String>) + Send + 'static) {
        std::thread::spawn(move || {
            for launch in self.0.incoming() {
                match launch.map_err(Into::into).and_then(receive) {
                    Ok(message) => launched(message.lines().map(str::to_owned).collect()),
                    Err(error) => eprintln!("Ciel: a second launch was not understood: {error}"),
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn the_second_copy_hands_over_its_arguments() {
        let id = format!("app.ciel.haze.test.{}", std::process::id());
        let Copy::First(waiting) = open(&id, &[]).unwrap() else {
            panic!("nothing else was open");
        };
        let (sender, received) = mpsc::channel();
        waiting.listen(move |args| sender.send(args).unwrap());
        let messages = [
            vec![],
            vec!["ciel://party/ab12cd".to_owned(), "two".to_owned()],
        ];
        for args in messages.iter().cycle().take(200) {
            assert!(matches!(open(&id, args).unwrap(), Copy::Second));
            let got = received.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(&got, args);
        }
    }

    #[test]
    fn a_launch_during_start_up_is_not_lost() {
        let id = format!("app.ciel.haze.test.early.{}", std::process::id());
        let Copy::First(waiting) = open(&id, &[]).unwrap() else {
            panic!("nothing else was open");
        };
        let link = vec!["ciel://party/ab12cd".to_owned()];
        let second = std::thread::spawn({
            let link = link.clone();
            move || matches!(open(&id, &link), Ok(Copy::Second))
        });
        // The first copy is still reading its files.
        std::thread::sleep(Duration::from_millis(200));
        let (sender, received) = mpsc::channel();
        waiting.listen(move |args| sender.send(args).unwrap());
        assert_eq!(received.recv_timeout(Duration::from_secs(5)).unwrap(), link);
        assert!(second.join().unwrap());
    }
}
