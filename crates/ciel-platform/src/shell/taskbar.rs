//! Shuffle, previous, play, next and repeat, under the small picture of Ciel's window
//! that the taskbar shows.

use std::cell::{Cell, RefCell};

use anyhow::{Result, ensure};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
        UI::{
            Shell::{
                DefSubclassProc, ITaskbarList3, RemoveWindowSubclass, SetWindowSubclass, THB_FLAGS,
                THB_ICON, THB_TOOLTIP, THBF_DISABLED, THBF_ENABLED, THBN_CLICKED, THUMBBUTTON,
                TaskbarList,
            },
            WindowsAndMessaging::{
                ChangeWindowMessageFilterEx, HICON, MSGFLT_ALLOW, RegisterWindowMessageW,
                WM_COMMAND, WM_NCDESTROY,
            },
        },
    },
    core::w,
};

use super::{Picture, Press, fill};

const PRESSES: [Press; 5] = [
    Press::Shuffle,
    Press::Previous,
    Press::PlayPause,
    Press::Next,
    Press::Repeat,
];
/// Tells Ciel's buttons from any other part of the window.
const FIRST: u32 = 0xC1E0;

/// One button: which of the pictures it has, what it says, and whether it can be pressed.
#[derive(Clone, Copy, PartialEq)]
pub struct Face {
    pub picture: usize,
    pub tip: &'static str,
    pub enabled: bool,
}

struct Inner {
    list: ITaskbarList3,
    window: HWND,
    icons: RefCell<Vec<HICON>>,
    faces: Cell<[Face; 5]>,
    added: Cell<bool>,
    /// What Windows says once the window has its place on the taskbar, each time it gets one.
    ready: u32,
    pressed: Box<dyn Fn(Press)>,
}

/// There until the window closes.
pub struct Buttons(*const Inner);

impl Buttons {
    /// `pressed` is called on this thread.
    pub fn new(window: isize, faces: [Face; 5], pressed: impl Fn(Press) + 'static) -> Result<Self> {
        let window = HWND(window as _);
        // SAFETY: the window's thread has COM ready, as winit needs it too.
        let list: ITaskbarList3 =
            unsafe { CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER) }?;
        // SAFETY: plain calls; the name is a constant.
        let ready = unsafe {
            list.HrInit()?;
            RegisterWindowMessageW(w!("TaskbarButtonCreated"))
        };
        let inner = Box::into_raw(Box::new(Inner {
            list,
            window,
            icons: RefCell::default(),
            faces: Cell::new(faces),
            added: Cell::new(false),
            ready,
            pressed: Box::new(pressed),
        }));
        // SAFETY: `hear` frees what it is given with the window's very last message.
        let heard = unsafe {
            let _ = ChangeWindowMessageFilterEx(window, ready, MSGFLT_ALLOW, None);
            SetWindowSubclass(window, Some(hear), 1, inner as usize).as_bool()
        };
        ensure!(heard, "the taskbar buttons can’t be heard");
        Ok(Self(inner))
    }

    /// New pictures, as when the taskbar turns light or dark.
    pub fn set_pictures(&self, pictures: &[Picture]) {
        let icons = pictures.iter().map(|picture| {
            let icon = picture.icon().unwrap_or(std::ptr::null_mut());
            HICON(icon)
        });
        // SAFETY: Ciel ends with this window, so what `hear` frees is still there.
        let inner = unsafe { &*self.0 };
        inner.icons.replace(icons.collect());
        inner.show();
    }

    pub fn set(&self, faces: [Face; 5]) {
        // SAFETY: as above.
        let inner = unsafe { &*self.0 };
        if inner.faces.replace(faces) != faces {
            inner.show();
        }
    }
}

impl Inner {
    fn show(&self) {
        let icons = self.icons.borrow();
        if icons.is_empty() {
            return;
        }
        let mut id = FIRST;
        let buttons = self.faces.get().map(|face| {
            let mut button = THUMBBUTTON {
                dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
                iId: id,
                hIcon: icons.get(face.picture).copied().unwrap_or_default(),
                dwFlags: if face.enabled {
                    THBF_ENABLED
                } else {
                    THBF_DISABLED
                },
                ..Default::default()
            };
            id += 1;
            fill(&mut button.szTip, face.tip);
            button
        });
        // SAFETY: Windows copies the buttons. Both fail harmlessly while the window has no
        // place on the taskbar; `ready` comes once it does.
        unsafe {
            if self.added.get() {
                let _ = self.list.ThumbBarUpdateButtons(self.window, &buttons);
            } else {
                let added = self.list.ThumbBarAddButtons(self.window, &buttons);
                self.added.set(added.is_ok());
            }
        }
    }
}

unsafe extern "system" fn hear(
    window: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    inner: usize,
) -> LRESULT {
    let inner = inner as *mut Inner;
    // SAFETY: freed below with the last message the window gets, so it is there until then.
    let on = unsafe { &*inner };
    if message == on.ready {
        on.added.set(false);
        on.show();
    } else if message == WM_COMMAND && (w.0 >> 16) as u32 == THBN_CLICKED {
        let place = (w.0 as u32 & 0xffff).wrapping_sub(FIRST) as usize;
        if let Some(press) = PRESSES.get(place) {
            (on.pressed)(*press);
            return LRESULT(0);
        }
    } else if message == WM_NCDESTROY {
        // SAFETY: nothing hears this window after this.
        unsafe {
            let _ = RemoveWindowSubclass(window, Some(hear), 1);
            drop(Box::from_raw(inner));
        }
    }
    // SAFETY: passes the message on as it came.
    unsafe { DefSubclassProc(window, message, w, l) }
}
