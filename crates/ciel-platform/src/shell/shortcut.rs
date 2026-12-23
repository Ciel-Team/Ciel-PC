//! The shortcuts to Ciel on the desktop and in Start, which show the Ciel icon chosen.

use std::path::{Path, PathBuf};

use anyhow::Result;
use windows::{
    Win32::{
        System::Com::{
            CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, IPersistFile, STGM_READWRITE,
        },
        UI::Shell::{
            FOLDERID_Desktop, FOLDERID_Programs, IShellLinkW, KF_FLAG_DEFAULT, SHCNE_ASSOCCHANGED,
            SHCNF_IDLIST, SHChangeNotify, SHGetKnownFolderPath, ShellLink,
        },
    },
    core::{GUID, HSTRING, Interface},
};

/// Shows `icon` on the installer's `Ciel` shortcuts to this program. Those not there, and
/// those opening another program (Ciel's Electron app installs a `Ciel` shortcut too, and a
/// development build is never the installed one), are left alone.
/// Call it on a thread with COM ready, as the window's is.
pub fn set_icon(icon: &Path) -> Result<()> {
    let program = std::env::current_exe()?;
    for folder in [FOLDERID_Desktop, FOLDERID_Programs] {
        let link = known(&folder)?.join("Ciel.lnk");
        if link.exists() {
            repoint(&link, icon, &program)?;
        }
    }
    // Makes Explorer redraw the shortcuts.
    //
    // SAFETY: a plain notification with nothing passed.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    Ok(())
}

fn known(folder: &GUID) -> Result<PathBuf> {
    // SAFETY: Windows gives the path; it is copied, then given back.
    unsafe {
        let path = SHGetKnownFolderPath(folder, KF_FLAG_DEFAULT, None)?;
        let copied = path.to_string();
        CoTaskMemFree(Some(path.0.cast()));
        Ok(copied?.into())
    }
}

/// Sets the icon of `link` when it opens `program`; says whether it did.
fn repoint(link: &Path, icon: &Path, program: &Path) -> Result<bool> {
    // SAFETY: COM is ready on this thread; the strings and buffer outlive the calls.
    unsafe {
        let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let file: IPersistFile = shell.cast()?;
        file.Load(&HSTRING::from(link), STGM_READWRITE)?;
        let mut target = [0u16; 1024];
        shell.GetPath(&mut target, std::ptr::null_mut(), 0)?;
        let end = target.iter().position(|&c| c == 0).unwrap_or(target.len());
        if !String::from_utf16_lossy(&target[..end])
            .eq_ignore_ascii_case(&program.to_string_lossy())
        {
            return Ok(false);
        }
        shell.SetIconLocation(&HSTRING::from(icon), 0)?;
        file.Save(None, true)?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

    #[test]
    fn only_this_programs_shortcuts_change() {
        let folder = std::env::temp_dir().join(format!("ciel-shortcut-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let link = folder.join("Ciel.lnk");
        let other = Path::new(r"C:\Windows\notepad.exe");
        // SAFETY: COM on this test's own thread; the strings outlive the calls.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let shell: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            shell.SetPath(&HSTRING::from(other)).unwrap();
            shell
                .cast::<IPersistFile>()
                .unwrap()
                .Save(&HSTRING::from(link.as_path()), true)
                .unwrap();
        }
        let icon = folder.join("ciel.ico");
        assert!(!repoint(&link, &icon, Path::new(r"C:\Program Files\Ciel\ciel.exe")).unwrap());
        assert!(repoint(&link, &icon, other).unwrap());
        std::fs::remove_dir_all(&folder).ok();
    }
}
