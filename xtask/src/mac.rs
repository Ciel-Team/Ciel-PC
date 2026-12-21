//! The Mac's release: `Ciel.app` with Snow as its icon, signed for this Mac only (ad hoc),
//! in `Ciel-<version>-mac-<arm64|x64>.dmg` as 2.x's releases name theirs, so updates and
//! going back to 2.x take the same kind of file.
//! shortcut: not notarized, so the first open needs right-click > Open; notarize with an
//! Apple Developer ID once there is one.

use std::{fs, os::unix::fs::symlink, path::Path, process::Command};

use anyhow::{Context, Result, ensure};

pub fn package(release: &Path, dist: &Path, version: &str) -> Result<()> {
    let staged = dist.join("mac");
    let _ = fs::remove_dir_all(&staged);
    let app = staged.join("Ciel.app");
    fs::create_dir_all(app.join("Contents/MacOS"))?;
    fs::create_dir_all(app.join("Contents/Resources"))?;
    fs::copy(release.join("ciel"), app.join("Contents/MacOS/ciel"))
        .context("build ciel-app first")?;
    fs::write(
        app.join("Contents/Info.plist"),
        crate::package::mac_info(version),
    )?;
    let snow = fs::read("crates/ciel-app/assets/brand/snow-original.png")?;
    fs::write(
        app.join("Contents/Resources/ciel.icns"),
        crate::package::icns(&snow),
    )?;
    run(Command::new("codesign")
        .args(["--force", "--deep", "--sign", "-"])
        .arg(&app))?;
    // Dragged onto Applications from the disk image, as Mac apps are.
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
