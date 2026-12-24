//! Microsoft's ONNX Runtime, which Windows downloads like a model rather than carrying it.
//! It is kept in `target` for the tests and the release; ciel-audio's `ENGINE` pins its sum.

use std::{env, fs, path::PathBuf, process::Command, sync::atomic::AtomicBool};

use anyhow::{Context, Result, ensure};
use ciel_core::updates::{self, Asset};

const VERSION: &str = "1.31.0";
/// Of the Windows x64 archive, as GitHub lists it.
const SHA256: &str = "3958d8a44984160692c1b4ffd0de3cb48f8c39f9d34bb31e433db06e30b82195";
const SIZE: u64 = 82_887_349;

/// The folder holding `onnxruntime.dll` and its licences, fetched if they aren't there.
pub fn fetch() -> Result<PathBuf> {
    let folder = PathBuf::from(format!("target/onnxruntime-{VERSION}"));
    let licences = folder.join("ENGINE_LICENSES.txt");
    // Written last, so a half-done run starts over.
    if licences.is_file() {
        return Ok(folder);
    }
    let name = format!("onnxruntime-win-x64-{VERSION}");
    let base = "https://github.com/microsoft/onnxruntime/releases/download";
    let archive = Asset {
        name: format!("{name}.zip"),
        url: format!("{base}/v{VERSION}/{name}.zip"),
        size: Some(SIZE),
        sha256: SHA256.into(),
    };
    println!("> fetching {name}.zip");
    let zip = updates::download(&archive, &folder, &AtomicBool::new(false), |_| {})?;
    let inside = ["lib/onnxruntime.dll", "LICENSE", "ThirdPartyNotices.txt"];
    // Windows' own tar reads zips; the one a Git shell finds first does not.
    let windows = env::var_os("SystemRoot").context("Windows has a SystemRoot")?;
    let done = Command::new(PathBuf::from(windows).join("System32/tar.exe"))
        .arg("-xf")
        .arg(&zip)
        .arg("-C")
        .arg(&folder)
        .arg("--strip-components=1")
        .args(inside.map(|file| format!("{name}/{file}")))
        .status()?;
    ensure!(done.success(), "couldn't unpack {name}.zip");
    fs::rename(
        folder.join("lib/onnxruntime.dll"),
        folder.join("onnxruntime.dll"),
    )?;
    let mut text = fs::read_to_string(folder.join("LICENSE"))?;
    text += &fs::read_to_string(folder.join("ThirdPartyNotices.txt"))?;
    fs::remove_file(zip)?;
    fs::write(licences, text)?;
    Ok(folder)
}
