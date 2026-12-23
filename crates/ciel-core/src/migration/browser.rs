//! Reads version 2's browser storage directly, for users who never ran 2.1.0's export. It
//! is a LevelDB database with keys like `_<origin>\0<kind><key>`, where kind 0 means
//! UTF-16 and 1 means Latin-1. A copy is read, so the original is never touched.

use std::{collections::HashMap, fs, path::Path};

use anyhow::{Context, Result};
use rusty_leveldb::{DB, LdbIterator, Options};

use super::FOLDER;

/// Where version 2's window is served from.
const ORIGIN: &[u8] = b"_app://ciel\0";

fn text(bytes: &[u8]) -> Option<String> {
    let (kind, rest) = bytes.split_first()?;
    match kind {
        0 => {
            let units: Vec<u16> = rest
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&pair| u16::from_le_bytes(pair))
                .collect();
            String::from_utf16(&units).ok()
        }
        1 => Some(rest.iter().map(|&byte| char::from(byte)).collect()),
        _ => None,
    }
}

fn read(copy: &Path) -> Result<HashMap<String, String>> {
    let options = Options {
        create_if_missing: false,
        ..Options::default()
    };
    let mut db = DB::open(copy, options).context("2.x's browser storage can't be opened")?;
    let mut entries = db
        .new_iter()
        .context("2.x's browser storage can't be read")?;
    let mut found = HashMap::new();
    while let Some((key, value)) = entries.next() {
        let key = key.strip_prefix(ORIGIN).and_then(text);
        if let (Some(key), Some(value)) = (key, text(&value)) {
            found.insert(key, value);
        }
    }
    Ok(found)
}

/// Every localStorage key and its text, as version 2 left them.
pub fn local_storage(profile: &Path) -> Result<HashMap<String, String>> {
    let copy = profile.join(FOLDER).join("browser-copy");
    let _ = fs::remove_dir_all(&copy);
    fs::create_dir_all(&copy)?;
    let copied = || -> Result<()> {
        for entry in fs::read_dir(profile.join("Local Storage").join("leveldb"))? {
            let entry = entry?;
            // Version 2 holds this lock while it is running.
            if entry.file_name() != "LOCK" && entry.file_type()?.is_file() {
                fs::copy(entry.path(), copy.join(entry.file_name()))?;
            }
        }
        Ok(())
    };
    let found = copied().and_then(|()| read(&copy));
    // The copy holds everything version 2 saved, so delete it right away.
    let _ = fs::remove_dir_all(&copy);
    found
}
