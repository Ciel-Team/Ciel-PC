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

/// Shows `icon` on the installer's `Ciel` shortcuts; those not there are left alone.
/// Call it on a thread with COM ready, as the window's is.
pub fn set_icon(icon: &Path) -> Result<()> {
    for folder in [FOLDERID_Desktop, FOLDERID_Programs] {
        let link = known(&folder)?.join("Ciel.lnk");
        if link.exists() {
            repoint(&link, icon)?;
        }
    }
    // Explorer draws the shortcuts again.
    // SAFETY: a plain notice with nothing passed.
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

fn repoint(link: &Path, icon: &Path) -> Result<()> {
    // SAFETY: COM is ready on this thread; the strings outlive the calls.
    unsafe {
        let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let file: IPersistFile = shell.cast()?;
        file.Load(&HSTRING::from(link), STGM_READWRITE)?;
        shell.SetIconLocation(&HSTRING::from(icon), 0)?;
        file.Save(None, true)?;
    }
    Ok(())
}
