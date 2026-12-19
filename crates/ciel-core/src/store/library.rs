//! The listener's library folder: `Music/Ciel`, or one beside the app's own files.

use std::{
    fs,
    io::Result,
    path::{Path, PathBuf},
};

const FOLDERS: [&str; 5] = ["cache", "config", "thumbnails", "songs", "lyrics"];

pub struct Library {
    pub root: PathBuf,
}

impl Library {
    /// Once the fallback folder exists it stays in use, so a library never splits in two.
    pub fn open(profile: &Path, music: Option<PathBuf>) -> Result<Self> {
        let fallback = profile.join("CielLibrary");
        if !fallback.exists()
            && let Some(root) = music
            && prepare(&root).is_ok()
        {
            return Ok(Self { root });
        }
        prepare(&fallback)?;
        Ok(Self { root: fallback })
    }
}

fn prepare(root: &Path) -> Result<()> {
    for folder in FOLDERS {
        fs::create_dir_all(root.join(folder))?;
    }
    let probe = root.join("cache").join(".writable");
    fs::write(&probe, [])?;
    fs::remove_file(probe)
}
