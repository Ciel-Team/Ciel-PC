//! `cargo xtask check` runs every check a change must pass; `cargo xtask package` builds
//! a release (package.rs); `cargo xtask nightly-version` names the next nightly.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context, Result, bail, ensure};

mod engine;
#[cfg(target_os = "macos")]
mod mac;
mod package;

const LONGEST_FILE: usize = 400;

fn main() -> Result<()> {
    // Asked every time, since a copied build folder would remember the old path.
    let here = env::var_os("CARGO_MANIFEST_DIR").context("run this through cargo")?;
    env::set_current_dir(Path::new(&here).join(".."))?;
    match env::args().nth(1).as_deref() {
        Some("check") => {}
        Some("package") => return package::package(),
        Some("nightly-version") => return nightly_version(),
        _ => bail!("the commands are: check, package and nightly-version"),
    }
    tidy()?;
    cargo(&["fmt", "--all", "--check"])?;
    cargo(&[
        "clippy",
        "--all-targets",
        "--locked",
        "--",
        "-D",
        "warnings",
    ])?;
    // The model tests run on it.
    if cfg!(all(windows, target_arch = "x86_64")) {
        engine::fetch()?;
    }
    cargo(&["test", "--locked"])?;
    println!("Everything is in order.");
    Ok(())
}

/// Prints what the nightly workflow builds next, given GitHub's list of releases on stdin.
fn nightly_version() -> Result<()> {
    let releases = std::io::read_to_string(std::io::stdin())?;
    let next = ciel_core::updates::next_nightly(&releases, ciel_core::updates::VERSION)?;
    println!("{next}");
    Ok(())
}

pub(crate) fn cargo(args: &[&str]) -> Result<()> {
    println!("> cargo {}", args.join(" "));
    let done = Command::new(env::var_os("CARGO").context("run this through cargo")?)
        .args(args)
        .status()?;
    ensure!(done.success(), "cargo {} failed", args[0]);
    Ok(())
}

/// A rule the compiler does not check: files must stay short.
fn tidy() -> Result<()> {
    let mut files = Vec::new();
    for folder in ["crates", "xtask"] {
        find(Path::new(folder), &mut files)?;
    }
    let mut long = Vec::new();
    for file in &files {
        let lines = fs::read_to_string(file)?.lines().count();
        if lines > LONGEST_FILE {
            let name = file.display();
            long.push(format!("{name}: {lines} lines, more than {LONGEST_FILE}"));
        }
    }
    ensure!(long.is_empty(), "not tidy:\n  {}", long.join("\n  "));
    println!("> {} files are tidy", files.len());
    Ok(())
}

fn find(folder: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            find(&path, files)?;
        } else if path.extension().is_some_and(|e| e == "rs") {
            files.push(path);
        }
    }
    Ok(())
}
