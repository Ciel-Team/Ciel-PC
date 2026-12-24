//! Ciel's picture beside the clock.

use std::ptr;

use anyhow::{Result, ensure};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Shell::{
            NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE,
            NIM_MODIFY, NIM_SETVERSION, NIN_BALLOONUSERCLICK, NIN_SELECT, NOTIFYICON_VERSION_4,
            NOTIFYICONDATAW, Shell_NotifyIconW,
        },
        WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetWindowLongPtrW,
            HICON, RegisterClassW, RegisterWindowMessageW, SetWindowLongPtrW, WM_APP,
            WM_CONTEXTMENU, WNDCLASSW,
        },
    },
};

use super::{Press, fill};
use crate::windows::wide;

const HEARD: u32 = WM_APP + 1;

struct Ears {
    pressed: Box<dyn Fn(Press)>,
    /// What Windows says when its taskbar starts again, without any pictures.
    again: u32,
}

/// There for as long as this is kept.
pub struct Tray {
    window: HWND,
    ears: *mut Ears,
    icon: HICON,
    tip: String,
}

impl Tray {
    /// `pressed` is called on this thread.
    pub fn new(picture: &super::Picture, pressed: impl Fn(Press) + 'static) -> Result<Self> {
        let icon = picture.icon().unwrap_or(ptr::null_mut());
        let name = wide("CielTray");
        // SAFETY: the names end in a zero and outlive the calls; the ears outlive the
        // window, which `drop` closes first.
        let (window, ears) = unsafe {
            let program = GetModuleHandleW(ptr::null());
            // Says no when the class is there from before, which is fine.
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(hear),
                hInstance: program,
                lpszClassName: name.as_ptr(),
                ..Default::default()
            });
            // A hidden window rather than a message-only one, which would never receive
            // `again`.
            let window = CreateWindowExW(
                0,
                name.as_ptr(),
                name.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                ptr::null_mut(),
                ptr::null_mut(),
                program,
                ptr::null(),
            );
            let ears = Box::into_raw(Box::new(Ears {
                pressed: Box::new(pressed),
                again: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
            }));
            SetWindowLongPtrW(window, GWLP_USERDATA, ears as isize);
            (window, ears)
        };
        let tray = Self {
            window,
            ears,
            icon,
            tip: "Ciel".into(),
        };
        ensure!(tray.add(), "Windows took no picture for its tray");
        Ok(tray)
    }

    /// Puts the picture there, again after Windows lost it.
    pub fn add(&self) -> bool {
        let mut about = self.about(NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP);
        about.uCallbackMessage = HEARD;
        about.hIcon = self.icon;
        fill(&mut about.szTip, &self.tip);
        about.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        tell(NIM_ADD, &about) && tell(NIM_SETVERSION, &about)
    }

    pub fn set_tip(&mut self, tip: &str) {
        if self.tip != tip {
            self.tip = tip.into();
            let mut about = self.about(NIF_TIP | NIF_SHOWTIP);
            fill(&mut about.szTip, tip);
            tell(NIM_MODIFY, &about);
        }
    }

    pub fn set_picture(&mut self, picture: &super::Picture) {
        if let Some(icon) = picture.icon() {
            self.icon = icon;
            let mut about = self.about(NIF_ICON);
            about.hIcon = icon;
            tell(NIM_MODIFY, &about);
        }
    }

    fn about(&self, parts: u32) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window,
            uID: 1,
            uFlags: parts,
            ..Default::default()
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        tell(NIM_DELETE, &self.about(0));
        // SAFETY: the window goes first, so nothing looks at the ears any more.
        unsafe {
            SetWindowLongPtrW(self.window, GWLP_USERDATA, 0);
            DestroyWindow(self.window);
            drop(Box::from_raw(self.ears));
        }
    }
}

/// A message beside the clock, from the icon `window` put there as its number `id`.
pub fn balloon(window: isize, id: u32, title: &str, text: &str) {
    let mut about = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window as HWND,
        uID: id,
        uFlags: NIF_INFO,
        dwInfoFlags: NIIF_INFO,
        ..Default::default()
    };
    fill(&mut about.szInfoTitle, title);
    fill(&mut about.szInfo, text);
    tell(NIM_MODIFY, &about);
}

fn tell(what: u32, about: &NOTIFYICONDATAW) -> bool {
    // SAFETY: the struct knows its size, and Windows copies it.
    unsafe { Shell_NotifyIconW(what, about) != 0 }
}

unsafe extern "system" fn hear(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: either nothing or the ears `new` put there, still alive.
    let ears = unsafe { (GetWindowLongPtrW(window, GWLP_USERDATA) as *const Ears).as_ref() };
    if let Some(ears) = ears {
        let press = match (message, (l & 0xffff) as u32) {
            (HEARD, NIN_SELECT | NIN_BALLOONUSERCLICK) => Some(Press::Open),
            (HEARD, WM_CONTEXTMENU) => Some(Press::Menu),
            _ if message == ears.again => Some(Press::TrayLost),
            _ => None,
        };
        if let Some(press) = press {
            (ears.pressed)(press);
            return 0;
        }
    }
    // SAFETY: passes the message on as it came.
    unsafe { DefWindowProcW(window, message, w, l) }
}
