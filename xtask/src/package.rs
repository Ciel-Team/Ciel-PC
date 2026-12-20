//! `cargo xtask package`: the Windows installer (`installer/ciel.nsi`) and the AI models,
//! in `target/dist`, which is what a release carries (`docs/phase-8.md`): Automix's and
//! karaoke's from this repository, the rest from the phone's `aimodels` release.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context, Result, ensure};

const MODELS: [&str; 2] = [
    "crates/ciel-audio/models/beat_this_final0_q8.onnx",
    "crates/ciel-audio/models/vocals_umxhq_int8.onnx",
];

/// The phone's models from its `aimodels` release, each as `crates/ciel-app/src/models.rs` pins it.
// shortcut: these sums repeat models.rs by hand; read them from one list if a third copy appears.
const FETCHED: [(&str, &str, u64); 5] = [
    (
        "stems_scnet_q8.onnx",
        "2b7ea1b451dc18a4c51d25ffbd4e4b3d4570bd9a1798425ba421f05b29abede5",
        26_844_182,
    ),
    (
        "minilm-l6-v2-int8.onnx",
        "afdb6f1a0e45b715d0bb9b11772f032c399babd23bfc31fed1c170afc848bdb1",
        22_972_370,
    ),
    (
        "minilm-vocab.txt",
        "07eced375cec144d27c900241f3e339478dec958f92fddbc551f295c992038a3",
        231_508,
    ),
    (
        "real_esrgan_general_x4v3.onnx",
        "604aa55f73e84ffc2e423289c5e3973478476a67c8bf0b6ac85d8ed1958dd35e",
        165_681,
    ),
    (
        "real_esrgan_general_x4v3.data",
        "512d0ec9940c2e9d85d27f2952f12a0b77b7841dc22df4ce9f3ea458bc98f37f",
        4_836_096,
    ),
];
const AIMODELS: &str = "https://github.com/diimhaze/Ciel/releases/download/aimodels";

pub fn package() -> Result<()> {
    super::cargo(&["build", "--release", "--locked", "-p", "ciel-app"])?;
    let root = env::current_dir()?;
    let release = root.join("target/release");
    let dist = root.join("target/dist");
    fs::create_dir_all(&dist)?;
    let version =
        version(&fs::read_to_string("Cargo.toml")?).context("no version in Cargo.toml")?;
    let icon = newest(&release.join("build"), "ciel-app", "out/icon.ico")
        .context("build ciel-app first")?;
    let done = Command::new(makensis()?)
        .current_dir(&dist)
        .arg("/NOCD")
        .arg(format!("/DVERSION={version}"))
        .arg(format!("/DAPP={}", release.display()))
        .arg(format!("/DICON={}", icon.display()))
        .arg(root.join("installer/ciel.nsi"))
        .status()?;
    ensure!(done.success(), "makensis failed");
    for model in MODELS {
        let model = Path::new(model);
        fs::copy(
            model,
            dist.join(model.file_name().context("a model has a name")?),
        )?;
    }
    fetch_models(&dist)?;
    println!("> target/dist holds release v{version}: the installer and every AI model");
    Ok(())
}

/// The other models, from the phone's release, each checked against its sum; kept once fetched.
fn fetch_models(dist: &Path) -> Result<()> {
    let stop = std::sync::atomic::AtomicBool::new(false);
    for (name, sha256, size) in FETCHED {
        let kept = dist.join(name);
        if kept.metadata().is_ok_and(|meta| meta.len() == size)
            && ciel_core::updates::file_sum(&kept).is_ok_and(|sum| sum == sha256)
        {
            continue;
        }
        println!("> fetching {name}");
        let asset = ciel_core::updates::Asset {
            name: name.into(),
            url: format!("{AIMODELS}/{name}"),
            size: Some(size),
            sha256: sha256.into(),
        };
        ciel_core::updates::download(&asset, dist, &stop, |_| {})?;
    }
    Ok(())
}

/// The workspace's version: the first `version = "..."` line.
fn version(manifest: &str) -> Option<String> {
    manifest.lines().find_map(|line| {
        let rest = line
            .trim()
            .strip_prefix("version")?
            .trim_start()
            .strip_prefix('=')?;
        Some(rest.trim().trim_matches('"').to_owned())
    })
}

/// The newest `<folder>/<prefix>*/<file>` or `<folder>/<prefix>/*/<file>`: cargo keeps one
/// per build of ciel-app, in either layout depending on its version.
fn newest(folder: &Path, prefix: &str, file: &str) -> Option<PathBuf> {
    fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(prefix))
        .flat_map(|entry| {
            let inner = fs::read_dir(entry.path()).into_iter().flatten().flatten();
            let inner: Vec<PathBuf> = inner.map(|entry| entry.path().join(file)).collect();
            [entry.path().join(file)].into_iter().chain(inner)
        })
        .filter_map(|path| Some((path.metadata().ok()?.modified().ok()?, path)))
        .max()
        .map(|(_, path)| path)
}

/// `MAKENSIS`, else the NSIS electron-builder keeps in its cache.
fn makensis() -> Result<PathBuf> {
    if let Some(path) = env::var_os("MAKENSIS") {
        return Ok(path.into());
    }
    let cache = PathBuf::from(env::var_os("LOCALAPPDATA").context("LOCALAPPDATA is unset")?)
        .join("electron-builder/Cache/nsis-3.0.4.1");
    fs::read_dir(&cache)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path().join("Bin/makensis.exe"))
        .find(|path| path.is_file())
        .context("no makensis: set MAKENSIS, or build 2.x once so electron-builder fetches NSIS")
}

#[test]
fn the_version_is_the_first_one() {
    let manifest = "[workspace.package]\nedition = \"2024\"\nversion = \"3.0.0-beta.1\"\n";
    assert_eq!(version(manifest).as_deref(), Some("3.0.0-beta.1"));
}
