//! Where things are on the screens, in their own pixels.

use windows_registry::CURRENT_USER;
use windows_sys::Win32::{
    Foundation::{POINT, RECT},
    Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, MONITORINFO,
        MonitorFromPoint,
    },
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        WindowsAndMessaging::{
            GetCursorPos, GetForegroundWindow, GetWindowRect, HWND_TOPMOST, SWP_NOACTIVATE,
            SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
        },
    },
};

const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const TASKBAR: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Area {
    fn of(r: RECT) -> Self {
        Self {
            x: r.left,
            y: r.top,
            width: r.right - r.left,
            height: r.bottom - r.top,
        }
    }

    pub fn bottom(&self) -> i32 {
        self.y + self.height
    }

    pub fn right(&self) -> i32 {
        self.x + self.width
    }

    /// Whether all of `other` is in here.
    pub fn holds(&self, other: Self) -> bool {
        other.x >= self.x
            && other.y >= self.y
            && other.right() <= self.right()
            && other.bottom() <= self.bottom()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Screen {
    pub all: Area,
    /// Without the taskbar.
    pub free: Area,
    pub scale: f32,
}

pub fn cursor() -> (i32, i32) {
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: Windows fills in the point.
    unsafe { GetCursorPos(&mut at) };
    (at.x, at.y)
}

/// The screen this point is on or nearest to; the main one without a point.
pub fn screen(at: Option<(i32, i32)>) -> Screen {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let (mut across, mut down) = (96, 96);
    let (x, y) = at.unwrap_or_default();
    let nearest = match at {
        Some(_) => MONITOR_DEFAULTTONEAREST,
        None => MONITOR_DEFAULTTOPRIMARY,
    };
    // SAFETY: Windows fills in the structs, whose size it is told.
    unsafe {
        let monitor = MonitorFromPoint(POINT { x, y }, nearest);
        GetMonitorInfoW(monitor, &mut info);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut across, &mut down);
    }
    Screen {
        all: Area::of(info.rcMonitor),
        free: Area::of(info.rcWork),
        scale: across as f32 / 96.0,
    }
}

/// Whether a window covers the whole main screen, as a game or a film does.
pub fn is_covered() -> bool {
    let mut rect = RECT::default();
    // SAFETY: Windows fills in the rectangle, or leaves it empty without a window.
    unsafe { GetWindowRect(GetForegroundWindow(), &mut rect) };
    let all = screen(None).all;
    rect.right > rect.left && Area::of(rect).holds(all) && !is_desktop()
}

/// The desktop itself covers the screen too.
fn is_desktop() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetClassNameW;
    let mut name = [0u16; 32];
    // SAFETY: Windows writes at most the room it is told of.
    let length = unsafe { GetClassNameW(GetForegroundWindow(), name.as_mut_ptr(), 32) };
    let name = String::from_utf16_lossy(&name[..length.max(0) as usize]);
    matches!(name.as_str(), "Progman" | "WorkerW")
}

/// Over everything else, the taskbar included, without taking the keyboard.
pub fn lift(window: isize) {
    let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE;
    // SAFETY: only the order of the windows changes.
    unsafe { SetWindowPos(window as _, HWND_TOPMOST, 0, 0, 0, 0, flags) };
}

/// Rounded corners, as Windows 11 gives a framed window and version 2's; older Windows
/// keeps them square.
pub fn round(window: isize) {
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
    };
    let round = DWMWCP_ROUND;
    // SAFETY: Windows reads one number from it; a refusal leaves the corners as they were.
    unsafe {
        DwmSetWindowAttribute(
            window as _,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&raw const round).cast(),
            size_of_val(&round) as u32,
        )
    };
}

/// Clicks on this window leave the keyboard where it was, and it has no taskbar button.
pub fn keep_out_of_the_way(window: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongPtrW, IsWindowVisible, SW_HIDE, SW_SHOWNA, SetWindowLongPtrW,
        ShowWindow, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };
    // SAFETY: the window is Ciel's own, and these are plain numbers.
    unsafe {
        let style = GetWindowLongPtrW(window as _, GWL_EXSTYLE);
        let wanted =
            (style & !(WS_EX_APPWINDOW as isize)) | (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) as isize;
        if style == wanted {
            return;
        }
        // The window library rewrites the style as it shows a window, which gives it a
        // button. The taskbar only takes it away from a window that is shown anew.
        let shown = IsWindowVisible(window as _) != 0;
        if shown {
            ShowWindow(window as _, SW_HIDE);
        }
        SetWindowLongPtrW(window as _, GWL_EXSTYLE, wanted);
        if shown {
            ShowWindow(window as _, SW_SHOWNA);
        }
    }
}

/// Only this part of the window is there, to see or to press; all of it without one.
pub fn show_only(window: isize, part: Option<Area>) {
    use windows_sys::Win32::Graphics::Gdi::{CreateRectRgn, SetWindowRgn};
    // SAFETY: Windows owns the region once the window has it.
    unsafe {
        let region = part.map_or(std::ptr::null_mut(), |part| {
            CreateRectRgn(part.x, part.y, part.right(), part.bottom())
        });
        SetWindowRgn(window as _, region, 1);
    }
}

/// A small menu at the pointer. Waits until something is picked, or nothing.
pub fn ask(window: isize, rows: &[&str]) -> Option<usize> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, DestroyMenu, MF_STRING, SetForegroundWindow, TPM_NONOTIFY,
        TPM_RETURNCMD, TrackPopupMenu,
    };
    let (x, y) = cursor();
    // SAFETY: the texts end in a zero and outlive the calls, and the menu is let go of.
    let picked = unsafe {
        let menu = CreatePopupMenu();
        for (at, row) in rows.iter().enumerate() {
            AppendMenuW(menu, MF_STRING, at + 1, crate::windows::wide(row).as_ptr());
        }
        // Without it, a click elsewhere would not close the menu.
        SetForegroundWindow(window as _);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY;
        let picked = TrackPopupMenu(menu, flags, x, y, 0, window as _, std::ptr::null());
        DestroyMenu(menu);
        picked
    };
    usize::try_from(picked).ok()?.checked_sub(1)
}

/// Whether the taskbar is light.
pub fn is_light() -> bool {
    let read = |key: &windows_registry::Key| key.get_u32("SystemUsesLightTheme");
    CURRENT_USER
        .open(PERSONALIZE)
        .and_then(|key| read(&key))
        .is_ok_and(|light| light == 1)
}

/// Whether the taskbar's pictures are in the middle, as they are unless moved.
pub fn is_centred() -> bool {
    CURRENT_USER
        .open(TASKBAR)
        .and_then(|key| key.get_u32("TaskbarAl"))
        != Ok(0)
}
