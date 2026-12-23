//! Audio files arriving from a paired device: a start, sealed pieces in
//! order, a finish. The finished file is imported into Local Music.

use std::{
    collections::HashMap,
    fs::{self, File},
    io::Write,
    path::PathBuf,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use ciel_core::link::{hex, open_piece, random};

pub const MOST_BYTES: u64 = 1 << 30;
const KINDS: [&str; 10] = [
    "mp3", "m4a", "aac", "flac", "wav", "ogg", "opus", "alac", "aiff", "aif",
];
const AT_ONCE: usize = 4;
/// A transfer nothing has arrived for this long is given up.
const IDLE: Duration = Duration::from_secs(10 * 60);

/// Whether a name is a plain audio file name: no folders, nothing odd.
pub fn is_audio(name: &str) -> bool {
    let plain = (1..=180).contains(&name.chars().count())
        && !name.starts_with('.')
        && !name
            .chars()
            .any(|c| c.is_control() || r#"/\<>:"|?*"#.contains(c));
    let kind = name.rsplit_once('.').map(|(_, kind)| kind.to_lowercase());
    plain && kind.is_some_and(|kind| KINDS.contains(&kind.as_str()))
}

struct Arriving {
    /// Its own folder, holding the file under its real name.
    folder: PathBuf,
    file: File,
    name: String,
    from: String,
    size: u64,
    got: u64,
    next: u64,
    heard: Instant,
}

/// The transfers under way.
#[derive(Default)]
pub struct Inbox {
    arriving: HashMap<String, Arriving>,
}

impl Inbox {
    /// Makes way for a file of `size` bytes, under `folder`, and names the transfer.
    pub fn start(&mut self, folder: PathBuf, from: &str, name: &str, size: u64) -> Result<String> {
        let stale: Vec<String> = self
            .arriving
            .iter()
            .filter(|(_, one)| one.heard.elapsed() > IDLE)
            .map(|(id, _)| id.clone())
            .collect();
        for id in stale {
            self.drop_one(&id);
        }
        if !is_audio(name) || size == 0 || size > MOST_BYTES {
            bail!("That isn't an audio file this computer takes");
        }
        if self.arriving.len() >= AT_ONCE {
            bail!("Too many files at once");
        }
        let id = hex(&random::<16>());
        let folder = folder.join(&id);
        fs::create_dir_all(&folder)?;
        let file = File::create(folder.join(name))?;
        let arriving = Arriving {
            folder,
            file,
            name: name.to_owned(),
            from: from.to_owned(),
            size,
            got: 0,
            next: 0,
            heard: Instant::now(),
        };
        self.arriving.insert(id.clone(), arriving);
        Ok(id)
    }

    /// The next piece, from the device that started the transfer, sealed with its key.
    pub fn chunk(&mut self, id: &str, from: &str, key: &str, index: u64, data: &str) -> Result<()> {
        let one = self.arriving.get_mut(id).filter(|one| one.from == from);
        let one = one.context("No such transfer")?;
        if index != one.next {
            bail!("A piece is missing");
        }
        let piece = open_piece(key, data).context("That piece didn't open")?;
        if one.got + piece.len() as u64 > one.size {
            self.drop_one(id);
            bail!("The file is larger than it said");
        }
        one.file.write_all(&piece)?;
        one.got += piece.len() as u64;
        one.next += 1;
        one.heard = Instant::now();
        Ok(())
    }

    /// The whole file, ready to be imported; `clean` it up afterwards.
    pub fn finish(&mut self, id: &str, from: &str) -> Result<PathBuf> {
        let whole = |one: &Arriving| one.from == from && one.got == one.size;
        if !self.arriving.get(id).is_some_and(whole) {
            self.drop_one(id);
            bail!("The file didn't arrive whole");
        }
        let one = self.arriving.remove(id).context("No such transfer")?;
        one.file.sync_all()?;
        Ok(one.folder.join(one.name))
    }

    fn drop_one(&mut self, id: &str) {
        if let Some(one) = self.arriving.remove(id) {
            drop(one.file);
            let _ = fs::remove_dir_all(one.folder);
        }
    }
}

/// Removes a finished file's temporary folder.
pub fn clean(file: &std::path::Path) {
    if let Some(folder) = file.parent() {
        let _ = fs::remove_dir_all(folder);
    }
}

#[cfg(test)]
mod tests {
    use ciel_core::link::seal_piece;

    use super::*;

    #[test]
    fn a_file_arrives_in_order_and_whole() {
        let folder = std::env::temp_dir().join(format!("ciel-inbox-{}", hex(&random::<8>())));
        let mut inbox = Inbox::default();
        assert!(inbox.start(folder.clone(), "a", "../x.mp3", 4).is_err());
        assert!(inbox.start(folder.clone(), "a", "x.exe", 4).is_err());
        let id = inbox.start(folder.clone(), "a", "song.MP3", 6).unwrap();
        let piece = seal_piece("key", b"abc");
        assert!(inbox.chunk(&id, "a", "key", 1, &piece).is_err());
        assert!(inbox.chunk(&id, "b", "key", 0, &piece).is_err());
        assert!(inbox.chunk(&id, "a", "other", 0, &piece).is_err());
        inbox.chunk(&id, "a", "key", 0, &piece).unwrap();
        inbox
            .chunk(&id, "a", "key", 1, &seal_piece("key", b"def"))
            .unwrap();
        let file = inbox.finish(&id, "a").unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"abcdef");
        clean(&file);
        let short = inbox.start(folder.clone(), "a", "s.flac", 9).unwrap();
        assert!(inbox.finish(&short, "a").is_err());
        let _ = fs::remove_dir_all(folder);
    }
}
