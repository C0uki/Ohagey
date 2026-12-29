//! What the user has set Windows to look like. Read every time something is
//! drawn, which is how a change shows without listening for one.

use ohagey_core::theme::{Colour, Theme};
use windows::Win32::Graphics::Gdi::{
    COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT, GetSysColor, SYS_COLOR_INDEX,
};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows::core::w;

use crate::registry;

pub fn theme() -> Theme {
    if is_high_contrast() {
        let [window, text, highlight, highlight_text] =
            [COLOR_WINDOW, COLOR_WINDOWTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT].map(system_colour);
        return Theme::high_contrast(window, text, highlight, highlight_text);
    }
    let dark = is_light(w!("AppsUseLightTheme")) == Some(false);
    let accent = registry::user_dword(w!("Software\\Microsoft\\Windows\\DWM"), w!("AccentColor"));
    // Windows' own, if the user never chose one.
    let default = if dark { 0x00FF_CD60 } else { 0x00D4_7800 };
    Theme::with_accent(Colour::from_bgr(accent.unwrap_or(default)), dark)
}

/// The taskbar's theme is separate from that of applications.
pub fn is_taskbar_dark() -> bool {
    is_light(w!("SystemUsesLightTheme")) == Some(false)
}

fn is_light(setting: windows::core::PCWSTR) -> Option<bool> {
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    registry::user_dword(key, setting).map(|value| value != 0)
}

pub fn is_high_contrast() -> bool {
    let size = size_of::<HIGHCONTRASTW>() as u32;
    let mut setting = HIGHCONTRASTW { cbSize: size, ..Default::default() };
    // SAFETY: the structure that this setting asks for, with its size.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            size,
            Some((&raw mut setting).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.is_ok() && setting.dwFlags.contains(HCF_HIGHCONTRASTON)
}

fn system_colour(index: SYS_COLOR_INDEX) -> Colour {
    // SAFETY: takes a number.
    Colour::from_bgr(unsafe { GetSysColor(index) })
}
