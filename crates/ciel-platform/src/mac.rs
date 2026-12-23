//! The Mac folder chooser and clipboard, through AppleScript (`osascript`), and the Linux
//! choosers, through `zenity`. Compiled on every system so it is always checked.

use std::{path::PathBuf, process::Command};

use anyhow::{Context, Result, bail, ensure};

/// The Mac's own window for choosing a folder. `None` when the person cancels it.
pub fn pick_folder(title: &str) -> Result<Option<PathBuf>> {
    if cfg!(target_os = "linux") {
        return zenity(&["--directory", "--title", title]);
    }
    let script = format!(
        "POSIX path of (choose folder with prompt {})",
        quoted(title)
    );
    let said = osascript(&script)?;
    if !said.status.success() {
        // -128 is AppleScript's "User canceled".
        let cancelled = String::from_utf8_lossy(&said.stderr).contains("-128");
        return match cancelled {
            true => Ok(None),
            false => bail!(
                "the folder chooser failed: {}",
                String::from_utf8_lossy(&said.stderr)
            ),
        };
    }
    let path = String::from_utf8(said.stdout)?;
    Ok(Some(path.trim_end_matches('\n').into()))
}

/// The Mac's own window for choosing a file. `None` when the person cancels it.
pub fn pick_file(title: &str) -> Result<Option<PathBuf>> {
    if cfg!(target_os = "linux") {
        return zenity(&["--title", title]);
    }
    let script = format!("POSIX path of (choose file with prompt {})", quoted(title));
    let said = osascript(&script)?;
    if !said.status.success() {
        return match String::from_utf8_lossy(&said.stderr).contains("-128") {
            true => Ok(None),
            false => bail!("the file chooser failed"),
        };
    }
    Ok(Some(
        String::from_utf8(said.stdout)?
            .trim_end_matches('\n')
            .into(),
    ))
}

/// Puts a PNG on the clipboard, as a picture.
pub fn copy_png(png: &[u8]) -> Result<()> {
    let file = std::env::temp_dir().join(format!("ciel-copy-{}.png", std::process::id()));
    std::fs::write(&file, png)?;
    let script = format!(
        "set the clipboard to (read (POSIX file {}) as «class PNGf»)",
        quoted(&file.to_string_lossy())
    );
    let said = osascript(&script);
    let _ = std::fs::remove_file(&file);
    ensure!(said?.status.success(), "the clipboard refused the picture");
    Ok(())
}

/// GNOME's chooser, there on most Linux desktops. `None` when the person cancels it.
// shortcut: zenity only. Try kdialog too if a KDE desktop without zenity turns up.
fn zenity(args: &[&str]) -> Result<Option<PathBuf>> {
    let said = Command::new("zenity")
        .arg("--file-selection")
        .args(args)
        .output()
        .context("install zenity to choose files and folders")?;
    if !said.status.success() {
        return Ok(None);
    }
    let path = String::from_utf8(said.stdout)?;
    Ok(Some(path.trim_end_matches('\n').into()))
}

fn osascript(script: &str) -> Result<std::process::Output> {
    ensure!(cfg!(target_os = "macos"), "this only works on a Mac");
    Ok(Command::new("osascript").args(["-e", script]).output()?)
}

/// An AppleScript string: in quotes, with its quotes and backslashes escaped.
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

#[test]
fn text_is_quoted_for_applescript() {
    assert_eq!(quoted(r#"a "b" \c"#), r#""a \"b\" \\c""#);
    // Anywhere else this would open a real folder picker and wait for a click.
    assert!(!cfg!(windows) || pick_folder("x").is_err());
}
