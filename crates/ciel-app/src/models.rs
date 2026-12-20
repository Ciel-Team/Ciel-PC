//! The AI models behind Automix and karaoke. They are not in the app: the first time
//! one is needed it is fetched from the release this copy of Ciel came from, checked
//! against the size and SHA-256 built in, and kept in the profile's `models` folder.

use std::{
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

use anyhow::Result;
use ciel_audio::analysis::{ModelFile, find_models_with};
use ciel_core::updates::{self, Asset, REPOSITORY};

pub fn find_in(profile: &Path) {
    let folder = profile.join("models");
    find_models_with(move |file| find(&folder, file));
}

fn kept(path: &Path, file: &ModelFile) -> bool {
    let size = path.metadata().map(|meta| meta.len());
    size.is_ok_and(|size| size == file.size)
        && updates::file_sum(path).is_ok_and(|sum| sum == file.sha256)
}

fn find(folder: &Path, file: &ModelFile) -> Result<PathBuf> {
    let path = folder.join(file.name);
    if kept(&path, file) {
        return Ok(path);
    }
    // shortcut: a build from source has no release of its own, so it uses the repository's copy; a release build of a -dev version finds nothing.
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../ciel-audio/models")
        .join(file.name);
    if cfg!(debug_assertions) && kept(&source, file) {
        return Ok(source);
    }
    let version = env!("CARGO_PKG_VERSION");
    let asset = Asset {
        name: file.name.into(),
        url: format!(
            "https://github.com/{REPOSITORY}/releases/download/v{version}/{}",
            file.name
        ),
        size: Some(file.size),
        sha256: file.sha256.into(),
    };
    eprintln!("models: fetching {} from v{version}", file.name);
    updates::download(&asset, folder, &AtomicBool::new(false), |_| {})
}
