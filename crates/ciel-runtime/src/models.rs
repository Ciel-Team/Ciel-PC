//! The AI models, the same set the phone uses, and on Windows the engine that runs them.
//! They are not bundled: each is downloaded from this build's release, checked against a
//! built-in size and SHA-256, and kept in the profile's `models` folder. Each downloads by
//! itself when a feature first needs it.

use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, Once, OnceLock, PoisonError, atomic::AtomicBool},
    thread,
};

use anyhow::{Context, Result};
use ciel_audio::analysis::{
    ENGINE, ENGINE_FOLDER, MODEL_FILES, Model as Runner, ModelFile, find_models_with,
};
use ciel_core::updates::{self, Asset, REPOSITORY};

/// One model as Settings lists it, in the phone's words.
pub struct Model {
    pub title: &'static str,
    pub purpose: &'static str,
    pub license: &'static str,
    pub files: &'static [&'static ModelFile],
}

pub static STEMS: Runner = Runner::new(ModelFile {
    name: "stems_scnet_q8.onnx",
    sha256: "2b7ea1b451dc18a4c51d25ffbd4e4b3d4570bd9a1798425ba421f05b29abede5",
    size: 26_844_182,
});
pub static TEXT: Runner = Runner::new(ModelFile {
    name: "minilm-l6-v2-int8.onnx",
    sha256: "afdb6f1a0e45b715d0bb9b11772f032c399babd23bfc31fed1c170afc848bdb1",
    size: 22_972_370,
});
pub static WORDS: ModelFile = ModelFile {
    name: "minilm-vocab.txt",
    sha256: "07eced375cec144d27c900241f3e339478dec958f92fddbc551f295c992038a3",
    size: 231_508,
};
pub static SHARPEN: Runner = Runner::new(ModelFile {
    name: "real_esrgan_general_x4v3.onnx",
    sha256: "604aa55f73e84ffc2e423289c5e3973478476a67c8bf0b6ac85d8ed1958dd35e",
    size: 165_681,
});
pub static SHARPEN_WEIGHTS: ModelFile = ModelFile {
    name: "real_esrgan_general_x4v3.data",
    sha256: "512d0ec9940c2e9d85d27f2952f12a0b77b7841dc22df4ce9f3ea458bc98f37f",
    size: 4_836_096,
};

pub static MODELS: [Model; 5] = [
    Model {
        title: "Beats",
        purpose: "Finds the beat and the bar, so Automix blends songs in time.",
        license: "MIT · Beat This! (CPJKU)",
        files: &[MODEL_FILES[0]],
    },
    Model {
        title: "Voice",
        purpose: "Hears where the singing is, for Automix's blends and karaoke.",
        license: "MIT · open-unmix umxhq (Sony, Inria)",
        files: &[MODEL_FILES[1]],
    },
    Model {
        title: "Stems",
        purpose: "Splits a song into drums, bass, voice and the rest, for cleaner karaoke.",
        license: "MIT · SCNet",
        files: &[&STEMS.file],
    },
    Model {
        title: "Text understanding",
        purpose: "Compares your playlist description with each search, so the closest matches rank higher.",
        license: "Apache-2.0 · all-MiniLM-L6-v2",
        files: &[&TEXT.file, &WORDS],
    },
    Model {
        title: "Artwork sharpening",
        purpose: "Upscales and cleans up low-resolution cover art. The original is always kept.",
        license: "BSD-3-Clause · Real-ESRGAN",
        files: &[&SHARPEN.file, &SHARPEN_WEIGHTS],
    },
];

/// Where one of [`MODELS`] stands, as Settings shows it.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Missing,
    /// How far, from 0 to 1.
    Downloading(f64),
    Failed(String),
    Ready,
}

/// Downloads started from Settings: how far each is, or why it stopped.
static ASKED: Mutex<[Option<Result<f64, String>>; 5]> = Mutex::new([const { None }; 5]);

fn asked() -> MutexGuard<'static, [Option<Result<f64, String>>; 5]> {
    ASKED.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn bytes(model: &Model) -> u64 {
    model.files.iter().map(|file| file.size).sum()
}

pub fn state(at: usize) -> State {
    shown(&asked()[at], installed(MODELS[at].files))
}

fn shown(asked: &Option<Result<f64, String>>, installed: bool) -> State {
    match asked {
        Some(Ok(done)) => State::Downloading(*done),
        _ if installed => State::Ready,
        Some(Err(why)) => State::Failed(why.clone()),
        None => State::Missing,
    }
}

/// Fetches a model's files without making the caller wait. Nothing while it already is.
pub fn download(at: usize) {
    let Some(folder) = installed_folder() else {
        return;
    };
    {
        let mut asked = asked();
        if matches!(asked[at], Some(Ok(_))) {
            return;
        }
        asked[at] = Some(Ok(0.0));
    }
    thread::spawn(move || {
        // The engine too, so that a model fetched ahead of time works offline.
        let files = || ENGINE.iter().chain(MODELS[at].files).copied();
        let total = files().map(|file| file.size).sum::<u64>() as f64;
        let mut before = 0;
        let done = files().try_for_each(|file| {
            let start = before;
            before += file.size;
            if is_kept(folder, file) {
                return Ok(());
            }
            let told = |part| {
                asked()[at] = Some(Ok((start as f64 + part * file.size as f64) / total));
            };
            fetch(folder, file, &AtomicBool::new(false), told).map(drop)
        });
        asked()[at] = done.err().map(|why| Err(format!("{why:#}")));
    });
}

/// Deletes a model's files. A feature that needs them downloads them again.
pub fn remove(at: usize) -> Result<()> {
    let folder = installed_folder().context("Ciel hasn’t started yet")?;
    for file in MODELS[at].files {
        match fs::remove_file(folder.join(file.name)) {
            Err(problem) if problem.kind() != ErrorKind::NotFound => return Err(problem.into()),
            _ => {}
        }
    }
    asked()[at] = None;
    Ok(())
}

/// The profile's models folder, once Ciel has started.
static FOLDER: OnceLock<PathBuf> = OnceLock::new();

/// The models folder, once Ciel has started.
pub fn installed_folder() -> Option<&'static Path> {
    FOLDER.get().map(PathBuf::as_path)
}

/// Whether every file is in the profile, at its size.
pub fn installed(files: &[&ModelFile]) -> bool {
    FOLDER
        .get()
        .is_some_and(|folder| files.iter().all(|file| is_present(folder, file)))
}

pub fn folder(profile: &Path) -> PathBuf {
    profile.join("models")
}

pub fn find_in(profile: &Path) {
    let folder = folder(profile);
    let _ = FOLDER.set(folder.clone());
    find_models_with(move |file| find(&folder, file));
}

/// Whether the file is there at its size: a quick look, as `find` checks the sum.
pub fn is_present(folder: &Path, file: &ModelFile) -> bool {
    folder
        .join(file.name)
        .metadata()
        .is_ok_and(|meta| meta.len() == file.size)
}

/// Whether the file is in the folder, whole and the right one.
pub fn is_kept(folder: &Path, file: &ModelFile) -> bool {
    let path = folder.join(file.name);
    let size = path.metadata().map(|meta| meta.len());
    size.is_ok_and(|size| size == file.size)
        && updates::file_sum(&path).is_ok_and(|sum| sum == file.sha256)
}

/// Fetches one file from this build's release, telling `progress` how far it got.
pub fn fetch(
    folder: &Path,
    file: &ModelFile,
    cancel: &AtomicBool,
    progress: impl FnMut(f64),
) -> Result<PathBuf> {
    // Every model needs the engine, so two may ask for it at once and write over each other.
    static ENGINE_FETCH: Mutex<()> = Mutex::new(());
    let engine = ENGINE.iter().any(|engine| engine.name == file.name);
    let _one = engine.then(|| ENGINE_FETCH.lock().unwrap_or_else(PoisonError::into_inner));
    if engine && is_kept(folder, file) {
        return Ok(folder.join(file.name));
    }
    let tag = updates::release_tag(updates::VERSION);
    eprintln!("models: fetching {} from {tag}", file.name);
    let mut progress = progress;
    let mut get = |release: String| {
        let asset = Asset {
            name: file.name.into(),
            url: format!("https://github.com/{release}/{}", file.name),
            size: Some(file.size),
            sha256: file.sha256.into(),
        };
        updates::download(&asset, folder, cancel, &mut progress)
    };
    get(format!("{REPOSITORY}/releases/download/{tag}")).or_else(|first| {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(first);
        }
        // A nightly's release is taken down once the next is out: the newest stable
        // carries the same files. The phone's public release of the models comes last,
        // for when this app's releases can't be read (a private repository).
        get(format!("{REPOSITORY}/releases/latest/download"))
            .or_else(|_| get(AIMODELS.into()))
            .map_err(|_| first)
    })
}

/// The phone's public release of the AI models, the same files as each Ciel release carries.
const AIMODELS: &str = "diimhaze/Ciel/releases/download/aimodels";

fn find(folder: &Path, file: &ModelFile) -> Result<PathBuf> {
    if is_kept(folder, file) {
        return Ok(folder.join(file.name));
    }
    // shortcut: a build from source has no release of its own, so it uses the
    // repository's copy (the engine: the one `cargo xtask check` fetched); a release build
    // of a -dev version finds nothing.
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let engine = format!("../../target/{ENGINE_FOLDER}");
    for source in [here.join("../ciel-audio/models"), here.join(engine)] {
        if cfg!(debug_assertions) && is_kept(&source, file) {
            return Ok(source.join(file.name));
        }
    }
    fetch(folder, file, &AtomicBool::new(false), |_| {})
}

/// Gets the stems model the first time Karaoke runs, without making it wait.
fn fetch_stems() {
    static ASKED: Once = Once::new();
    ASKED.call_once(|| {
        let Some(folder) = installed_folder() else {
            return;
        };
        thread::spawn(move || {
            if !is_present(folder, &STEMS.file)
                && let Err(problem) = fetch(folder, &STEMS.file, &AtomicBool::new(false), |_| {})
            {
                eprintln!("karaoke: stems model: {problem:#}");
            }
        });
    });
}

/// Karaoke's voice mask for a window: from the stems, which part voice from the rest more
/// cleanly, else from the voice model while they are still on their way.
pub fn voice_mask(left: &[f32], right: &[f32]) -> Option<(Vec<u8>, usize)> {
    fetch_stems();
    let stems = installed(&[&STEMS.file])
        .then(|| ciel_audio::analysis::stem_vocal_mask(&STEMS, left, right))
        .flatten();
    stems.or_else(|| ciel_audio::analysis::vocal_mask(left, right))
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use super::*;

    #[test]
    fn a_download_under_way_shows_before_the_files_do() {
        assert_eq!(shown(&None, false), State::Missing);
        assert_eq!(shown(&Some(Ok(0.5)), true), State::Downloading(0.5));
        let failed = Some(Err("no".to_owned()));
        assert_eq!(shown(&failed, false), State::Failed("no".into()));
        assert_eq!(shown(&failed, true), State::Ready);
    }

    #[test]
    #[ignore = "downloads from GitHub"]
    fn a_model_comes_from_the_public_release_when_ours_cannot_be_read() {
        let folder = std::env::temp_dir().join("ciel-model-test");
        let _ = std::fs::remove_dir_all(&folder);
        let got = fetch(&folder, &SHARPEN.file, &AtomicBool::new(false), |_| {}).unwrap();
        assert!(is_kept(&folder, &SHARPEN.file), "{}", got.display());
        let _ = std::fs::remove_dir_all(folder);
    }

    /// A sung-like tone: harmonics on a wavering pitch, in syllables.
    fn singing(seconds: f32) -> Vec<f32> {
        let count = (seconds * 44_100.0) as usize;
        let mut phase = 0f32;
        (0..count)
            .map(|i| {
                let t = i as f32 / 44_100.0;
                phase += TAU * 220.0 * (1.0 + 0.02 * (TAU * 5.0 * t).sin()) / 44_100.0;
                let syllable = (TAU * 2.0 * t).sin().max(0.0);
                (1..8)
                    .map(|h| (phase * h as f32).sin() / h as f32)
                    .sum::<f32>()
                    * 0.2
                    * syllable
            })
            .collect()
    }

    /// Noise hits twice a second.
    fn drums(seconds: f32) -> Vec<f32> {
        let count = (seconds * 44_100.0) as usize;
        (0..count)
            .map(|i| {
                let since = (i % 22_050) as f32 / 44_100.0;
                (fastrand::f32() * 2.0 - 1.0) * 0.5 * (-since * 30.0).exp()
            })
            .collect()
    }

    fn voice_share(mask: &[u8]) -> f32 {
        mask.iter().map(|&v| f32::from(v)).sum::<f32>() / mask.len() as f32 / 255.0
    }

    #[test]
    #[ignore = "needs the stems model in the development profile"]
    fn the_stems_hear_singing_as_voice_and_drums_as_not() {
        let profile =
            PathBuf::from(std::env::var("APPDATA").unwrap()).join("app.ciel.haze.preview.project");
        find_in(&profile);
        let seconds = 959.0 * 1024.0 / 44_100.0;
        let started = std::time::Instant::now();
        let sung = singing(seconds);
        let (voice, frames) = ciel_audio::analysis::stem_vocal_mask(&STEMS, &sung, &sung).unwrap();
        println!("a karaoke window of stems in {:?}", started.elapsed());
        assert_eq!(frames, 960);
        assert_eq!(voice.len(), 2 * 2049 * 960);
        let hits = drums(seconds);
        let (beat, _) = ciel_audio::analysis::stem_vocal_mask(&STEMS, &hits, &hits).unwrap();
        let (sung, hit) = (voice_share(&voice), voice_share(&beat));
        println!("voice share: singing {sung:.2}, drums {hit:.2}");
        assert!(sung > hit + 0.2, "singing {sung:.2}, drums {hit:.2}");
    }
}
