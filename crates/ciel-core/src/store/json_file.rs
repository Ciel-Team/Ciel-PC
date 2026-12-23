//! One saved file: a JSON object that keeps every entry it doesn't know.

use std::{
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use serde_json::{Map, Value};

/// Version 2's file layout, so the file only changes where a value did.
#[derive(Clone, Copy)]
pub enum Layout {
    Pretty,
    Compact,
}

pub struct JsonFile {
    path: PathBuf,
    layout: Layout,
    values: Map<String, Value>,
    changed: bool,
}

impl JsonFile {
    /// A missing file reads as empty. A damaged one is renamed to `<name>.damaged`, not
    /// deleted.
    pub fn open(path: PathBuf, layout: Layout) -> Result<Self> {
        let values = match fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(values) => values,
                Err(_) => {
                    fs::rename(&path, beside(&path, "damaged"))
                        .with_context(|| format!("could not set aside {}", path.display()))?;
                    Map::new()
                }
            },
            Err(error) if error.kind() == ErrorKind::NotFound => Map::new(),
            Err(error) => {
                return Err(error).with_context(|| format!("could not read {}", path.display()));
            }
        };
        Ok(Self {
            path,
            layout,
            values,
            changed: false,
        })
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.values.get(key)
    }

    /// Every value in the file, as it is now.
    pub fn values(&self) -> &Map<String, Value> {
        &self.values
    }

    pub fn set(&mut self, key: &str, value: Value) {
        if self.values.get(key) != Some(&value) {
            self.values.insert(key.to_owned(), value);
            self.changed = true;
        }
    }

    pub fn remove(&mut self, key: &str) {
        self.changed |= self.values.shift_remove(key).is_some();
    }

    /// Writes a new file beside the old one, then swaps them, so a crash loses neither.
    pub fn save(&mut self) -> Result<()> {
        if !self.changed {
            return Ok(());
        }
        let text = match self.layout {
            Layout::Pretty => serde_json::to_vec_pretty(&self.values)?,
            Layout::Compact => serde_json::to_vec(&self.values)?,
        };
        self.replace(&text)
            .with_context(|| format!("could not save {}", self.path.display()))?;
        self.changed = false;
        Ok(())
    }

    fn replace(&self, text: &[u8]) -> std::io::Result<()> {
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder)?;
        }
        let new = beside(&self.path, "tmp");
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        // Some of these hold sign-ins: on macOS and Linux only their owner may read them.
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&new)?;
        file.write_all(text)?;
        file.sync_all()?;
        fs::rename(new, &self.path)
    }
}

fn beside(path: &Path, ending: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".");
    name.push(ending);
    name.into()
}
