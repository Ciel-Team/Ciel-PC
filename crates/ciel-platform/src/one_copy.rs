//! One running Ciel per person: a second launch hands its arguments to the first.

use std::{
    io::{Read, Write},
    time::Duration,
};

use anyhow::{Context, Result};
use interprocess::local_socket::{
    GenericNamespaced, Listener, ListenerOptions, Stream, ToNsName, prelude::*,
};

/// Far more than any link needs, so nothing can fill Ciel's memory through here.
const LONGEST_MESSAGE: u64 = 64 * 1024;

pub enum Copy {
    First(Waiting),
    /// Another copy is open and has been given the arguments.
    Second,
}

pub struct Waiting(Listener);

pub fn open(app_id: &str, args: &[String]) -> Result<Copy> {
    let person = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_default();
    let name = format!("{app_id}.{person}").to_ns_name::<GenericNamespaced>()?;
    if let Ok(mut first) = Stream::connect(name.clone()) {
        #[cfg(windows)]
        crate::windows::let_others_come_forward();
        first
            .write_all(args.join("\n").as_bytes())
            .context("Ciel is open but did not answer")?;
        return Ok(Copy::Second);
    }
    let listener = ListenerOptions::new()
        .name(name)
        .try_overwrite(true)
        .create_sync()
        .context("could not tell whether Ciel is already open")?;
    Ok(Copy::First(Waiting(listener)))
}

impl Waiting {
    /// Calls `launched` with the arguments of every later launch, on a thread of its own.
    pub fn listen(self, launched: impl Fn(Vec<String>) + Send + 'static) {
        std::thread::spawn(move || {
            for launch in self.0.incoming() {
                let mut text = String::new();
                let read = launch.and_then(|stream| {
                    let _ = stream.set_recv_timeout(Some(Duration::from_secs(2)));
                    stream.take(LONGEST_MESSAGE).read_to_string(&mut text)
                });
                match read {
                    Ok(_) => launched(text.lines().map(str::to_owned).collect()),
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
        for args in [
            vec![],
            vec!["ciel://party/ab12cd".to_owned(), "two".to_owned()],
        ] {
            assert!(matches!(open(&id, &args).unwrap(), Copy::Second));
            let got = received.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(got, args);
        }
    }
}
