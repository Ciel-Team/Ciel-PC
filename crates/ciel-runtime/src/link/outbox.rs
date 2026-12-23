//! Sending audio files to a paired device: over the network if it answers there, else over
//! Bluetooth. Nothing goes by way of a server.

use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, Result, anyhow, bail};
use ciel_core::link::{self, BLUETOOTH_SERVICE, Device, Me, auth, http, seal_piece};
use ciel_platform::bluetooth::{self, Stream};
use serde_json::{Value, json};

use super::inbox;

const PIECE: usize = 128 * 1024;
const WAIT: Duration = Duration::from_secs(120);

/// A way to a device: each call posts a body and reads the reply.
enum Way {
    Network(Box<Device>),
    Bluetooth(Stream),
}

impl Way {
    fn post(&mut self, me: &Me, device: &Device, path: &str, body: &str) -> Result<String> {
        match self {
            Self::Network(at) => link::call(at, me, path, Some(body), WAIT),
            Self::Bluetooth(line) => {
                let signed = auth::header(&me.id, &device.key, "POST", path, body.as_bytes());
                let (status, reply) = http::ask(line, "POST", path, Some(&signed), body)?;
                match status {
                    200..300 => Ok(reply),
                    _ => Err(anyhow!("{}: {reply}", device.name)),
                }
            }
        }
    }
}

/// Whether a `/hello` reply is from the device we mean.
fn is_it(hello: &str, device: &Device) -> bool {
    serde_json::from_str::<Value>(hello).is_ok_and(|hello| hello["id"] == device.id.as_str())
}

fn way_to(me: &Me, device: &Device) -> Result<Way> {
    // Signed: the phone and TV apps answer nothing unsigned.
    let there = link::call(device, me, "/hello", None, Duration::from_secs(3));
    if there.is_ok_and(|hello| is_it(&hello, device)) {
        return Ok(Way::Network(Box::new(device.clone())));
    }
    let found = bluetooth::find(BLUETOOTH_SERVICE, |line| {
        let signed = auth::header(&me.id, &device.key, "GET", "/hello", b"");
        let asked = http::ask(line, "GET", "/hello", Some(&signed), "");
        asked.is_ok_and(|(status, hello)| status == 200 && is_it(&hello, device))
    });
    // The reason Bluetooth failed matters less than that neither way worked.
    found.ok().flatten().map(Way::Bluetooth).with_context(|| {
        format!(
            "Couldn’t reach {}. Open Ciel on it, on this network, or pair the two in your Bluetooth settings.",
            device.name
        )
    })
}

/// Sends each file, telling `progress` the one being sent and how far along it is.
pub fn send(
    me: &Me,
    device: &Device,
    files: &[PathBuf],
    progress: impl Fn(&str, u8),
) -> Result<usize> {
    let mut way = way_to(me, device)?;
    for file in files {
        one(&mut way, me, device, file, &progress)?;
    }
    Ok(files.len())
}

fn one(
    way: &mut Way,
    me: &Me,
    device: &Device,
    file: &Path,
    progress: &impl Fn(&str, u8),
) -> Result<()> {
    let name = file.file_name().and_then(|name| name.to_str());
    let name = name.filter(|name| inbox::is_audio(name));
    let name = name.context("Only audio files can be sent")?;
    let mut input = File::open(file).with_context(|| format!("Couldn’t open {name}"))?;
    let size = input.metadata()?.len();
    if size == 0 || size > inbox::MOST_BYTES {
        bail!("{name} is empty, or over 1 GB");
    }
    progress(name, 0);
    let start = json!({ "name": name, "size": size }).to_string();
    let reply = way.post(me, device, "/files/start", &start)?;
    let reply: Value = serde_json::from_str(&reply)?;
    let id = reply["id"]
        .as_str()
        .context("The device didn’t take the file")?;
    let mut piece = vec![0; PIECE];
    let (mut index, mut sent) = (0u64, 0u64);
    loop {
        // A whole piece, unless the file ends first.
        let mut held = 0;
        while held < PIECE {
            match input.read(&mut piece[held..])? {
                0 => break,
                read => held += read,
            }
        }
        if held == 0 {
            break;
        }
        let data = seal_piece(&device.key, &piece[..held]);
        let body = json!({ "id": id, "index": index, "data": data }).to_string();
        way.post(me, device, "/files/chunk", &body)?;
        index += 1;
        sent += held as u64;
        progress(name, (sent * 100 / size).min(100) as u8);
    }
    way.post(
        me,
        device,
        "/files/finish",
        &json!({ "id": id }).to_string(),
    )?;
    Ok(())
}
