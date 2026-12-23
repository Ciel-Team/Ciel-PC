//! Opens a web page in the browser, or shows a file in the computer's file manager.

use std::{io, path::Path, process::Command};

/// A web page, in the browser the person chose.
pub fn link(url: &str) -> io::Result<()> {
    // Not explorer: given an address with `&` in it, it opens the Documents folder.
    let (program, before): (_, &[&str]) = if cfg!(windows) {
        ("rundll32", &["url.dll,FileProtocolHandler"])
    } else if cfg!(target_os = "macos") {
        ("open", &[])
    } else {
        ("xdg-open", &[])
    };
    let mut command = Command::new(program);
    command.args(before).arg(url).spawn().map(drop)
}

/// A file picked out in its folder, or a folder opened.
pub fn reveal(path: &Path) -> io::Result<()> {
    let file = path.is_file();
    let mut command = if cfg!(windows) {
        let mut explorer = Command::new("explorer");
        match file {
            true => explorer.arg(format!("/select,{}", path.display())),
            false => explorer.arg(path),
        };
        explorer
    } else if cfg!(target_os = "macos") {
        let mut finder = Command::new("open");
        if file {
            finder.arg("-R");
        }
        finder.arg(path);
        finder
    } else {
        // shortcut: Linux opens the folder without picking the file out; few file managers can.
        let mut opener = Command::new("xdg-open");
        opener.arg(if file {
            path.parent().unwrap_or(path)
        } else {
            path
        });
        opener
    };
    command.spawn().map(drop)
}
