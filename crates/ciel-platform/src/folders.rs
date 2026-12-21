//! Windows' own window for choosing a folder or a file.

use std::path::PathBuf;

use anyhow::Result;
use windows::{
    Win32::{
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoTaskMemFree, CoUninitialize,
        },
        UI::Shell::{FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH},
    },
    core::HSTRING,
};

/// Waits until the person picks a folder or closes the window, so call it on a thread
/// of its own. `None` when they closed it.
pub fn pick_folder(title: &str) -> Result<Option<PathBuf>> {
    open(title, true)
}

/// The same for one file.
pub fn pick_file(title: &str) -> Result<Option<PathBuf>> {
    open(title, false)
}

fn open(title: &str, folder: bool) -> Result<Option<PathBuf>> {
    unsafe {
        // The window needs a single-threaded apartment of its own.
        let started = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let picked = pick(title, folder);
        if started {
            CoUninitialize();
        }
        picked
    }
}

unsafe fn pick(title: &str, folder: bool) -> Result<Option<PathBuf>> {
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        if folder {
            dialog.SetOptions(dialog.GetOptions()? | FOS_PICKFOLDERS)?;
        }
        dialog.SetTitle(&HSTRING::from(title))?;
        // Closing the window comes back as an error too.
        if dialog.Show(None).is_err() {
            return Ok(None);
        }
        let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = name.to_string();
        CoTaskMemFree(Some(name.0.cast()));
        Ok(Some(PathBuf::from(path?)))
    }
}
