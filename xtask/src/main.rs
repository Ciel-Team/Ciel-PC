//! `cargo xtask check` runs every check a change must pass; `cargo xtask package` builds a
//! release (package.rs).

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context, Result, bail, ensure};

#[cfg(target_os = "macos")]
mod mac;
mod package;

const LONGEST_FILE: usize = 400;

fn main() -> Result<()> {
    // Asked each time, since a copied build folder would remember where it was built.
    let here = env::var_os("CARGO_MANIFEST_DIR").context("run this through cargo")?;
    env::set_current_dir(Path::new(&here).join(".."))?;
    match env::args().nth(1).as_deref() {
        Some("check") => {}
        Some("package") => return package::package(),
        _ => bail!("the commands are: cargo xtask check, cargo xtask package"),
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
    cargo(&["test", "--locked"])?;
    println!("Everything is in order.");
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

/// The rules the compiler doesn't know: short files, and colours and sizes in one place.
fn tidy() -> Result<()> {
    let mut files = Vec::new();
    for folder in ["crates", "trials", "xtask"] {
        find(Path::new(folder), &mut files)?;
    }
    let problems: Vec<String> = files
        .iter()
        .map(|file| Ok((file, fs::read_to_string(file)?)))
        .collect::<Result<Vec<_>>>()?
        .iter()
        .flat_map(|(file, text)| faults(file, text))
        .collect();
    if !problems.is_empty() {
        bail!("not tidy:\n  {}", problems.join("\n  "));
    }
    println!("> {} files are tidy", files.len());
    Ok(())
}

fn find(folder: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() && !path.ends_with("node_modules") {
            find(&path, files)?;
        } else if path.extension().is_some_and(|e| e == "rs" || e == "slint") {
            files.push(path);
        }
    }
    Ok(())
}

fn faults(file: &Path, text: &str) -> Vec<String> {
    let name = file.display();
    let mut faults = Vec::new();
    let lines = text.lines().count();
    if lines > LONGEST_FILE {
        faults.push(format!("{name}: {lines} lines, more than {LONGEST_FILE}"));
    }
    // Phase 0's trials came before this rule and leave once they are replaced.
    let is_screen = file.extension().is_some_and(|e| e == "slint") && file.starts_with("crates");
    if is_screen && !file.ends_with("tokens.slint") {
        for (number, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or_default();
            if has_colour(code) || has_size(code) {
                let place = number + 1;
                faults.push(format!(
                    "{name}:{place}: belongs in tokens.slint: {}",
                    code.trim()
                ));
            }
        }
    }
    faults
}

fn has_colour(code: &str) -> bool {
    code.split('#')
        .skip(1)
        .any(|rest| rest.starts_with(|c: char| c.is_ascii_hexdigit()))
}

/// A number with a unit, such as `12px` or `120ms`. Plain zeros are fine.
fn has_size(code: &str) -> bool {
    code.split(|c: char| !(c.is_ascii_alphanumeric() || c == '.'))
        .any(|word| {
            let number = word.trim_end_matches(|c: char| c.is_ascii_alphabetic());
            matches!(&word[number.len()..], "px" | "phx" | "rem" | "ms" | "s")
                && number.parse::<f32>().is_ok_and(|n| n != 0.0)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_untidy_screens() {
        let screen = Path::new("crates/ciel-app/ui/app.slint");
        for bad in [
            "background: #fff;",
            "width: 12px;",
            "animate x { duration: 1.5s; }",
        ] {
            assert_eq!(faults(screen, bad).len(), 1, "{bad}");
        }
        for good in [
            "width: Tokens.gutter;",
            "x: 0px;",
            "// 12px #fff",
            "z: 2;",
            "Icons.x2s",
        ] {
            assert!(faults(screen, good).is_empty(), "{good}");
        }
        assert!(faults(Path::new("crates/ciel-app/ui/tokens.slint"), "#fff 12px").is_empty());
        assert_eq!(faults(Path::new("a.rs"), &"\n".repeat(401)).len(), 1);
    }
}
