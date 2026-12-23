//! Small things only Windows asks for.

use std::path::Path;

use anyhow::{Result, ensure};
use windows::Networking::Connectivity::{NetworkCostType, NetworkInformation};
use windows_registry::CURRENT_USER;
use windows_sys::Win32::UI::{
    Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
    Shell::SetCurrentProcessExplicitAppUserModelID,
    WindowsAndMessaging::{
        ASFW_ANY, AllowSetForegroundWindow, MB_ICONERROR, MB_OK, MessageBoxW,
        SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SystemParametersInfoW,
    },
};

/// Groups Ciel's windows and shortcuts under its own ID on the taskbar.
pub fn set_app_id(app_id: &str) -> Result<()> {
    let id = wide(app_id);
    // SAFETY: `id` ends in a zero and outlives the call.
    let done = unsafe { SetCurrentProcessExplicitAppUserModelID(id.as_ptr()) };
    ensure!(done >= 0, "Windows refused the app ID ({done:#x})");
    Ok(())
}

/// Lets the copy already open bring its window to the front.
pub(crate) fn let_others_come_forward() {
    // SAFETY: takes a plain number and touches no memory.
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}

/// Makes `ciel://` links open this copy of Ciel, with the same registry entries version 2
/// writes.
pub fn open_ciel_links(exe: &Path) -> Result<()> {
    let key = CURRENT_USER.create(r"Software\Classes\ciel")?;
    key.set_string("", "URL:ciel")?;
    key.set_string("URL Protocol", "")?;
    key.create(r"shell\open\command")?
        .set_string("", format!("\"{}\" \"%1\"", exe.display()))?;
    Ok(())
}

/// Whether Windows' high-contrast themes are on.
pub fn wants_contrast() -> bool {
    let mut answer = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY: Windows fills in the struct, whose size it is told twice.
    let known = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            answer.cbSize,
            (&raw mut answer).cast(),
            0,
        )
    };
    known != 0 && answer.dwFlags & HCF_HIGHCONTRASTON != 0
}

/// Whether "Animation effects" is off.
pub fn wants_stillness() -> bool {
    let mut animates = 1i32;
    // SAFETY: Windows writes one BOOL, which is an i32, into `animates`.
    let known = unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut animates).cast(), 0)
    };
    known != 0 && animates == 0
}

/// Whether the internet here is paid for by the amount used. Unknown counts as no.
pub fn is_metered() -> bool {
    let cost = || {
        let connection = NetworkInformation::GetInternetConnectionProfile()?;
        connection.GetConnectionCost()?.NetworkCostType()
    };
    let paid = [NetworkCostType::Fixed, NetworkCostType::Variable];
    cost().is_ok_and(|cost: NetworkCostType| paid.contains(&cost))
}

pub(crate) fn show_problem(text: &str) {
    let (text, title) = (wide(text), wide("Ciel"));
    // SAFETY: both texts end in a zero and outlive the call.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR,
        )
    };
}

pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// The language Windows shows its menus in, as a tag such as `de-DE` or `zh-Hant-TW`.
pub fn language() -> Option<String> {
    use windows_sys::Win32::Globalization::{
        GetLocaleInfoW, GetUserDefaultUILanguage, LOCALE_SNAME,
    };
    // SAFETY: it only answers.
    let language = u32::from(unsafe { GetUserDefaultUILanguage() });
    let mut text = [0u16; 128];
    // SAFETY: Windows writes at most the room it is told of.
    let written =
        unsafe { GetLocaleInfoW(language, LOCALE_SNAME, text.as_mut_ptr(), text.len() as i32) };
    // The length counts the zero at the end.
    let length = usize::try_from(written).ok()?.checked_sub(1)?;
    String::from_utf16(&text[..length]).ok()
}

/// The country of the language this computer speaks, as its two letters and its name.
pub fn country() -> Option<(String, String)> {
    use windows_sys::Win32::Globalization::{
        GetLocaleInfoW, GetUserDefaultUILanguage, LOCALE_SENGLISHCOUNTRYNAME,
        LOCALE_SISO3166CTRYNAME,
    };
    // SAFETY: it only answers.
    let language = u32::from(unsafe { GetUserDefaultUILanguage() });
    let read = |kind| {
        let mut text = [0u16; 128];
        // SAFETY: Windows writes at most the room it is told of.
        let written =
            unsafe { GetLocaleInfoW(language, kind, text.as_mut_ptr(), text.len() as i32) };
        // The length counts the zero at the end.
        let length = usize::try_from(written).ok()?.checked_sub(1)?;
        String::from_utf16(&text[..length]).ok()
    };
    let code = read(LOCALE_SISO3166CTRYNAME).filter(|code| code.len() == 2)?;
    Some((code, read(LOCALE_SENGLISHCOUNTRYNAME)?))
}
