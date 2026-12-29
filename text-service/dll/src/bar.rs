//! Our buttons on the language bar. Windows shows the first one, あ or A, on
//! the taskbar.

use std::cell::Cell;
use std::rc::Rc;

use windows::Win32::Foundation::{E_INVALIDARG, HINSTANCE, POINT, RECT};
use windows::Win32::Graphics::Gdi::HBITMAP;
use windows::Win32::System::Ole::{CONNECT_E_ADVISELIMIT, CONNECT_E_CANNOTCONNECT, CONNECT_E_NOCONNECTION};
use windows::Win32::UI::Shell::{SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::TextServices::{
    GUID_LBI_INPUTMODE, ITfLangBarItem_Impl, ITfLangBarItemButton, ITfLangBarItemButton_Impl,
    ITfLangBarItemMgr, ITfLangBarItemSink, ITfMenu, ITfSource, ITfSource_Impl, ITfThreadMgr,
    TF_LANGBARITEMINFO, TF_LBI_ICON, TF_LBI_STATUS, TF_LBI_STATUS_DISABLED, TF_LBI_STATUS_HIDDEN,
    TF_LBI_STYLE_BTN_BUTTON, TF_LBI_STYLE_SHOWNINTRAY, TfLBIClick,
};
use windows::Win32::UI::WindowsAndMessaging::{
    HICON, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW, SW_SHOWNORMAL,
};
use windows::core::{
    BOOL, BSTR, ComObject, GUID, HSTRING, IUnknown, Interface, PCWSTR, Ref, Result, implement, w,
};

use crate::apartment::{Apartment, Slot};
use crate::guard::guarded;
use crate::ids::{BUTTON_WIDTH, FULL_WIDTH, SERVICE, icon};
use crate::log::log;
use crate::mode::{Mode, OPEN};
use crate::{module, registry};

const SINK_COOKIE: u32 = 1;
const MENU_SETTINGS: u32 = 1;

/// Icons for a light taskbar and a dark one. Windows does not recolour them.
struct Icons {
    light: u16,
    dark: u16,
}

struct State {
    id: GUID,
    name: &'static str,
    tooltip: &'static str,
    /// The compartment that a click turns on and off.
    switch: GUID,
    on: Icons,
    off: Icons,
    mode: Rc<Mode>,
    /// The sign-in screen, or UAC.
    secure: bool,
    status: Cell<u32>,
    sink: Slot<ITfLangBarItemSink>,
}

#[implement(ITfLangBarItemButton, ITfSource, Agile = false)]
struct Button {
    state: Apartment<State>,
}

impl State {
    fn tell(&self, what: u32) {
        if let Some(sink) = self.sink.get() {
            // SAFETY: a live object.
            let _ = unsafe { sink.OnUpdate(what) };
        }
    }

    fn set_status(&self, bit: u32, set: bool) {
        let before = self.status.get();
        let after = if set { before | bit } else { before & !bit };
        self.status.set(after);
        if after != before {
            self.tell(TF_LBI_STATUS | TF_LBI_ICON);
        }
    }

    fn icon(&self) -> Result<HICON> {
        let is_on = self.mode.is_on(&self.switch) && self.status.get() & TF_LBI_STATUS_DISABLED == 0;
        let icons = if is_on { &self.on } else { &self.off };
        // Asked every time, so that a change of theme shows at once.
        let icon = if is_taskbar_dark() { icons.dark } else { icons.light };
        let size = if self.secure { 24 } else { 16 };
        let name = PCWSTR(usize::from(icon) as *const u16);
        // SAFETY: a resource number of our own module.
        let icon = unsafe {
            LoadImageW(Some(HINSTANCE(module::handle()?.0)), name, IMAGE_ICON, size, size, LR_DEFAULTCOLOR)?
        };
        Ok(HICON(icon.0))
    }
}

/// The *system* theme, which is separate from that of applications.
fn is_taskbar_dark() -> bool {
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    registry::user_dword(key, w!("SystemUsesLightTheme")) == Some(0)
}

fn open_settings() -> Result<()> {
    let path = HSTRING::from(module::beside("OhageySettings.exe")?.as_path());
    let mut start = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpFile: PCWSTR(path.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: `path` outlives the call.
    unsafe { ShellExecuteExW(&mut start) }
}

impl ITfLangBarItem_Impl for Button_Impl {
    fn GetInfo(&self, info: *mut TF_LANGBARITEMINFO) -> Result<()> {
        guarded(|| {
            let state = self.state.get()?;
            let mut description = [0; 32];
            for (to, from) in description.iter_mut().zip(state.name.encode_utf16()) {
                *to = from;
            }
            let filled = TF_LANGBARITEMINFO {
                clsidService: SERVICE,
                guidItem: state.id,
                dwStyle: TF_LBI_STYLE_BTN_BUTTON | TF_LBI_STYLE_SHOWNINTRAY,
                ulSort: 0,
                szDescription: description,
            };
            if info.is_null() {
                return Err(E_INVALIDARG.into());
            }
            // SAFETY: the caller's structure.
            unsafe { info.write(filled) };
            Ok(())
        })
    }
    fn GetStatus(&self) -> Result<u32> {
        guarded(|| Ok(self.state.get()?.status.get()))
    }
    fn Show(&self, _: BOOL) -> Result<()> {
        guarded(|| {
            self.state.get()?.tell(TF_LBI_STATUS);
            Ok(())
        })
    }
    fn GetTooltipString(&self) -> Result<BSTR> {
        guarded(|| Ok(self.state.get()?.tooltip.into()))
    }
}

impl ITfLangBarItemButton_Impl for Button_Impl {
    fn OnClick(&self, _: TfLBIClick, _: &POINT, _: *const RECT) -> Result<()> {
        guarded(|| {
            let state = self.state.get()?;
            state.mode.toggle(&state.switch);
            Ok(())
        })
    }
    fn InitMenu(&self, menu: Ref<ITfMenu>) -> Result<()> {
        guarded(|| {
            // Nothing should be started from the sign-in screen.
            if self.state.get()?.secure {
                return Ok(());
            }
            let text: Vec<u16> = "おはぎーの設定".encode_utf16().collect();
            let no_picture = HBITMAP::default();
            // SAFETY: live objects, and no submenu.
            unsafe {
                menu.ok()?.AddMenuItem(MENU_SETTINGS, 0, no_picture, no_picture, &text, std::ptr::null_mut())
            }
        })
    }
    fn OnMenuSelect(&self, item: u32) -> Result<()> {
        guarded(|| {
            if item == MENU_SETTINGS
                && !self.state.get()?.secure
                && let Err(error) = open_settings()
            {
                // Refused in a Store application (decision 0031). There is no
                // good place to say so.
                log!("settings: {}", error.code());
            }
            Ok(())
        })
    }
    fn GetIcon(&self) -> Result<HICON> {
        guarded(|| self.state.get()?.icon())
    }
    fn GetText(&self) -> Result<BSTR> {
        guarded(|| Ok(self.state.get()?.name.into()))
    }
}

impl ITfSource_Impl for Button_Impl {
    fn AdviseSink(&self, interface: *const GUID, sink: Ref<IUnknown>) -> Result<u32> {
        guarded(|| {
            let state = self.state.get()?;
            // SAFETY: the caller's identifier.
            if unsafe { interface.as_ref() } != Some(&ITfLangBarItemSink::IID) {
                return Err(CONNECT_E_CANNOTCONNECT.into());
            }
            if state.sink.get().is_some() {
                return Err(CONNECT_E_ADVISELIMIT.into());
            }
            state.sink.set(Some(sink.ok()?.cast()?));
            Ok(SINK_COOKIE)
        })
    }
    fn UnadviseSink(&self, cookie: u32) -> Result<()> {
        guarded(|| {
            let sink = if cookie == SINK_COOKIE { self.state.get()?.sink.take() } else { None };
            sink.map(drop).ok_or_else(|| CONNECT_E_NOCONNECTION.into())
        })
    }
}

/// Our buttons, for as long as this exists.
pub struct LanguageBar {
    items: ITfLangBarItemMgr,
    buttons: Vec<ComObject<Button>>,
}

impl LanguageBar {
    pub fn new(threads: &ITfThreadMgr, mode: &Rc<Mode>, secure: bool) -> Result<Self> {
        let button = |id, name, tooltip, switch, on, off| {
            let mode = mode.clone();
            let (status, sink) = Default::default();
            let state = State { id, name, tooltip, switch, on, off, mode, secure, status, sink };
            ComObject::new(Button { state: Apartment::new(state) })
        };
        let bar = Self {
            items: threads.cast()?,
            buttons: vec![
                button(
                    GUID_LBI_INPUTMODE,
                    "入力モード",
                    "かな/英数の切り替え (半角/全角、英数)",
                    OPEN,
                    Icons { light: icon::KANA, dark: icon::KANA_DARK },
                    Icons { light: icon::LATIN, dark: icon::LATIN_DARK },
                ),
                button(
                    BUTTON_WIDTH,
                    "文字幅",
                    "全角/半角 (Shift+Space)",
                    FULL_WIDTH,
                    Icons { light: icon::FULL_WIDTH, dark: icon::FULL_WIDTH },
                    Icons { light: icon::HALF_WIDTH, dark: icon::HALF_WIDTH },
                ),
            ],
        };
        for button in &bar.buttons {
            // SAFETY: live objects.
            let added = unsafe { bar.items.AddItem(&button.to_interface::<ITfLangBarItemButton>()) };
            if let Err(error) = added {
                // Typing works without it.
                log!("language bar: {}", error.code());
            }
        }
        Ok(bar)
    }

    fn each(&self, act: impl Fn(&State)) {
        self.buttons.iter().filter_map(|button| button.state.get().ok()).for_each(act);
    }

    /// The mode changed.
    pub fn refresh(&self) {
        self.each(|button| button.tell(TF_LBI_STATUS | TF_LBI_ICON));
    }

    pub fn disable(&self, disabled: bool) {
        self.each(|button| button.set_status(TF_LBI_STATUS_DISABLED, disabled));
    }

    pub fn hide(&self, hidden: bool) {
        self.each(|button| button.set_status(TF_LBI_STATUS_HIDDEN, hidden));
    }

    pub fn remove(&self) {
        for button in &self.buttons {
            // SAFETY: live objects.
            let _ = unsafe { self.items.RemoveItem(&button.to_interface::<ITfLangBarItemButton>()) };
        }
    }
}
