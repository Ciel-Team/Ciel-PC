//! Which Ciel this is: the app ID, and the folders that go with it.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

pub const APP_ID: &str = "app.ciel.haze";

pub struct Identity {
    pub app_id: String,
}

impl Identity {
    /// `installed` is false for a copy run from the project. That copy gets an identity
    /// and folders of its own, so it can never touch a real listener's data.
    pub fn new(args: &[String], installed: bool) -> Self {
        let preview = args.iter().find_map(|arg| preview_name(arg));
        let app_id = match preview {
            Some("") => format!("{APP_ID}.preview"),
            Some(name) => format!("{APP_ID}.preview.{name}"),
            None if installed => APP_ID.to_owned(),
            None => format!("{APP_ID}.preview.project"),
        };
        Self { app_id }
    }

    /// Whether the program at `exe` was installed: the installers put a `resources` folder
    /// beside it, and a Mac app keeps its program inside the bundle.
    pub fn installed(exe: &Path) -> bool {
        exe.with_file_name("resources").is_dir()
            || exe
                .parent()
                .is_some_and(|folder| folder.ends_with("Contents/MacOS"))
    }

    pub fn is_preview(&self) -> bool {
        self.app_id != APP_ID
    }

    /// The folder for the app's own files, beside every other app's.
    pub fn profile(&self) -> Result<PathBuf> {
        let folders = dirs::config_dir().context("this computer has no app-data folder")?;
        Ok(folders.join(&self.app_id))
    }

    /// The listener's `Music/Ciel`, when there is one to use. A preview never does, even
    /// one started from an installed copy.
    pub fn music(&self) -> Option<PathBuf> {
        (!self.is_preview())
            .then(dirs::audio_dir)
            .flatten()
            .map(|music| music.join("Ciel"))
    }
}

/// `--preview-profile` gives "", and `--preview-profile=name` gives the name.
fn preview_name(arg: &str) -> Option<&str> {
    let rest = arg.strip_prefix("--preview-profile")?;
    if rest.is_empty() {
        return Some("");
    }
    let name = rest.strip_prefix('=')?;
    let allowed = |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-';
    ((1..=32).contains(&name.len()) && name.bytes().all(allowed)).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(arg: &str, installed: bool) -> String {
        Identity::new(&[arg.to_owned()], installed).app_id
    }

    #[test]
    fn knows_an_installed_copy_from_a_build() {
        let mac = "/Applications/Ciel.app/Contents/MacOS/ciel";
        assert!(Identity::installed(Path::new(mac)));
        assert!(!Identity::installed(Path::new("target/debug/ciel")));
    }

    #[test]
    fn keeps_todays_ids() {
        assert_eq!(id("", true), "app.ciel.haze");
        assert_eq!(id("--preview-profile", true), "app.ciel.haze.preview");
        assert_eq!(
            id("--preview-profile=a-1", true),
            "app.ciel.haze.preview.a-1"
        );
        assert_eq!(id("--preview-profile=../x", true), "app.ciel.haze");
        assert_eq!(id("--preview-profile=", true), "app.ciel.haze");
    }

    #[test]
    fn a_project_copy_never_uses_real_data() {
        let project = Identity::new(&[], false);
        assert!(project.is_preview());
        assert_eq!(project.music(), None);
        let preview = Identity::new(&["--preview-profile=a".to_owned()], true);
        assert_eq!(preview.music(), None);
    }
}
