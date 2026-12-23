//! Starts installing a downloaded version, newer or older, for once Ciel has closed.

use std::{path::Path, process::Command};

use anyhow::Result;

/// On a Mac: waits for Ciel to close, copies the `.app` out of the disk image beside the one
/// running, swaps them, and opens it again. The new copy is whole before the old one goes.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const MAC_SWAP: &str = r#"
pid="$1"; image="$2"; app="$3"
while kill -0 "$pid" 2>/dev/null; do sleep 0.5; done
place="$(mktemp -d)"
hdiutil attach -nobrowse -readonly -mountpoint "$place" "$image" || exit 1
new="$(ls -d "$place"/*.app | head -n 1)"
rm -rf "$app.new"
if ditto "$new" "$app.new"; then
    hdiutil detach "$place" -quiet
    rm -rf "$app" && mv "$app.new" "$app"
    xattr -dr com.apple.quarantine "$app" 2>/dev/null
else
    hdiutil detach "$place" -quiet
    rm -rf "$app.new"
fi
open "$app"
"#;

/// Starts it; Ciel then closes as usual, saving its place, before it is replaced.
pub fn install(file: &Path) -> Result<()> {
    if cfg!(windows) {
        // The installer switches version 2 used, which `installer/ciel.nsi` also accepts:
        // `/S` installs silently, `--force-run` reopens the app.
        Command::new(file)
            .args(["--updated", "/S", "--force-run"])
            .spawn()?;
    } else if cfg!(target_os = "macos") {
        let app = running_app()?;
        Command::new("/bin/sh")
            .args(["-c", MAC_SWAP, "swap"])
            .arg(std::process::id().to_string())
            .arg(file)
            .arg(app)
            .spawn()?;
    } else {
        anyhow::bail!("Updates install themselves on Windows and macOS only");
    }
    Ok(())
}

/// The `Ciel.app` this runs from: `Ciel.app/Contents/MacOS/ciel`.
fn running_app() -> Result<std::path::PathBuf> {
    let program = std::env::current_exe()?;
    let app = program.ancestors().nth(3).filter(|app| {
        app.extension().is_some_and(|end| end == "app")
            && program
                .parent()
                .is_some_and(|folder| folder.ends_with("Contents/MacOS"))
    });
    app.map(Path::to_path_buf)
        .ok_or_else(|| anyhow::anyhow!("Ciel isn't running from its .app, so it can't be replaced"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_swap_script_reads_as_shell() {
        // Every `if` is closed, and the old copy is removed only after the new one is
        // complete.
        let script = super::MAC_SWAP;
        assert_eq!(
            script.matches("if ").count(),
            script.matches("fi\n").count()
        );
        assert!(script.find("ditto").unwrap() < script.find("rm -rf \"$app\"").unwrap());
    }
}
