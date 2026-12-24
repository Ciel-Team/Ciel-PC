//! ONNX Runtime, which runs the models: where it comes from, and starting it.

use std::sync::{Mutex, OnceLock, PoisonError};

use anyhow::{Context, Result};
use ort::environment::Environment;

#[cfg(all(windows, target_arch = "x86_64"))]
use super::models::FINDER;
use super::models::ModelFile;

/// The runtime the models need, where the program doesn't carry it: Windows downloads
/// Microsoft's build like a model. Empty elsewhere.
pub const ENGINE: &[&ModelFile] = if cfg!(all(windows, target_arch = "x86_64")) {
    &[&ModelFile {
        name: "onnxruntime.dll",
        sha256: "0c42dc4e278f0968fdf9ebf1b1e54a74c657a9942e70803e453c91993451cf4c",
        size: 17_253_176,
    }]
} else {
    &[]
};
/// Where under `target` xtask's engine.rs puts it, for tests and builds from source.
pub const ENGINE_FOLDER: &str = "onnxruntime-1.31.0";

/// ONNX Runtime, started once. A failed start is tried again next time: the download may
/// only have needed a connection.
pub(super) fn environment() -> Result<&'static Environment> {
    static ENVIRONMENT: OnceLock<Environment> = OnceLock::new();
    static STARTING: Mutex<()> = Mutex::new(());
    let _one = STARTING.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(environment) = ENVIRONMENT.get() {
        return Ok(environment);
    }
    #[cfg(all(windows, target_arch = "x86_64"))]
    let builder = {
        let finder = FINDER.get().context("nowhere to get the runtime from")?;
        ort::init_from(finder(ENGINE[0])?)?
    };
    #[cfg(not(all(windows, target_arch = "x86_64")))]
    let builder = ort::init();
    let started = builder.with_name("ciel").build();
    let environment = started.ok().context("the models' runtime didn't start")?;
    Ok(ENVIRONMENT.get_or_init(|| environment))
}
