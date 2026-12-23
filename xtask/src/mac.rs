//! The Mac release: `Ciel.app` signed ad hoc, packed as
//! `Ciel-<version>-mac-<arm64|x64>.dmg` like version 2, so updating or going back uses
//! the same file type.
//!
//! shortcut: not notarised, so first launch needs right-click > Open. Notarise once there
//! is an Apple Developer ID.

use std::{fs, os::unix::fs::symlink, path::Path, process::Command};

use anyhow::{Context, Result, ensure};

pub fn package(release: &Path, dist: &Path, version: &str) -> Result<()> {
    let staged = dist.join("mac");
    let _ = fs::remove_dir_all(&staged);
    let app = staged.join("Ciel.app");
    fs::create_dir_all(app.join("Contents/MacOS"))?;
    fs::create_dir_all(app.join("Contents/Resources"))?;
    fs::copy(release.join("ciel"), app.join("Contents/MacOS/ciel"))
        .context("build ciel-ui first")?;
    fs::write(
        app.join("Contents/Info.plist"),
        crate::package::mac_info(version),
    )?;
    let snow = fs::read("crates/ciel-ui/assets/brand/snow-original.png")?;
    fs::copy("LICENSE", app.join("Contents/Resources/LICENSE"))?;
    fs::copy(
        release.join("NOTICES.txt"),
        app.join("Contents/Resources/NOTICES.txt"),
    )?;
    fs::write(
        app.join("Contents/Resources/ciel.icns"),
        crate::package::icns(&snow),
    )?;
    run(Command::new("codesign")
        .args(["--force", "--deep", "--sign", "-"])
        .arg(&app))?;
    // Drag to Applications from the disk image, as usual on a Mac.
    symlink("/Applications", staged.join("Applications"))?;
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    };
    let image = dist.join(format!("Ciel-{version}-mac-{arch}.dmg"));
    let _ = fs::remove_file(&image);
    run(Command::new("hdiutil")
        .args([
            "create",
            "-volname",
            "Ciel",
            "-format",
            "UDZO",
            "-srcfolder",
        ])
        .arg(&staged)
        .arg(&image))?;
    fs::remove_dir_all(&staged)?;
    Ok(())
}

fn run(command: &mut Command) -> Result<()> {
    let done = command.status()?;
    ensure!(done.success(), "{command:?} failed");
    Ok(())
}
