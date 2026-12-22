//! Opening Ciel when the person signs in to the computer.

use anyhow::Result;

#[cfg(windows)]
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

#[cfg(windows)]
pub fn opens_at_sign_in(app_id: &str) -> bool {
    let key = windows_registry::CURRENT_USER.open(RUN);
    key.and_then(|key| key.get_string(app_id)).is_ok()
}

#[cfg(windows)]
pub fn set_opens_at_sign_in(app_id: &str, on: bool) -> Result<()> {
    if on {
        let exe = std::env::current_exe()?;
        let key = windows_registry::CURRENT_USER.create(RUN)?;
        key.set_string(app_id, format!("\"{}\"", exe.display()))?;
    } else if opens_at_sign_in(app_id) {
        windows_registry::CURRENT_USER
            .create(RUN)?
            .remove_value(app_id)?;
    }
    Ok(())
}

/// The file whose being there makes the computer open Ciel.
#[cfg(unix)]
fn file(app_id: &str) -> Option<std::path::PathBuf> {
    let home = std::path::PathBuf::from(std::env::var_os("HOME")?);
    Some(if cfg!(target_os = "macos") {
        home.join(format!("Library/LaunchAgents/{app_id}.plist"))
    } else {
        let config = std::env::var_os("XDG_CONFIG_HOME");
        let config = config.map_or_else(|| home.join(".config"), Into::into);
        config.join(format!("autostart/{app_id}.desktop"))
    })
}

#[cfg(unix)]
pub fn opens_at_sign_in(app_id: &str) -> bool {
    file(app_id).is_some_and(|file| file.exists())
}

#[cfg(unix)]
pub fn set_opens_at_sign_in(app_id: &str, on: bool) -> Result<()> {
    use anyhow::Context;

    let file = file(app_id).context("there is no home folder")?;
    if !on {
        return match std::fs::remove_file(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        };
    }
    // An AppImage runs from a passing folder; the file itself is what to open again.
    let exe = match std::env::var_os("APPIMAGE") {
        Some(image) => image.into(),
        None => std::env::current_exe()?,
    };
    let exe = exe.to_string_lossy();
    let contents = match cfg!(target_os = "macos") {
        true => launch_agent(app_id, &exe),
        false => desktop_entry(&exe),
    };
    std::fs::create_dir_all(file.parent().context("the file has no folder")?)?;
    Ok(std::fs::write(file, contents)?)
}

/// Linux's way of saying it, quoted as desktop entries want.
#[cfg(any(unix, test))]
fn desktop_entry(exe: &str) -> String {
    let mut quoted = String::new();
    for letter in exe.chars() {
        match letter {
            '"' | '`' | '$' | '\\' => quoted.push('\\'),
            '%' => quoted.push('%'),
            _ => {}
        }
        quoted.push(letter);
    }
    format!("[Desktop Entry]\nType=Application\nName=Ciel\nExec=\"{quoted}\"\n")
}

/// macOS's way of saying it.
#[cfg(any(unix, test))]
fn launch_agent(app_id: &str, exe: &str) -> String {
    let exe = exe
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>{app_id}</string>
  <key>ProgramArguments</key><array><string>{exe}</string></array>
  <key>RunAtLoad</key><true/>
</dict>
</plist>
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn odd_folder_names_survive_both_formats() {
        let entry = desktop_entry(r#"/opt/a "b" $c 100%/ciel"#);
        assert!(entry.contains(r#"Exec="/opt/a \"b\" \$c 100%%/ciel""#));
        assert!(launch_agent("id", "/A&B/<ciel>").contains("/A&amp;B/&lt;ciel&gt;"));
    }
}
