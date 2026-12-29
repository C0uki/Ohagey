//! How text looks while it is being typed. The application draws it.

use std::cell::Cell;

use windows::Win32::Foundation::{COLORREF, E_INVALIDARG, E_NOTIMPL, S_FALSE};
use windows::Win32::UI::TextServices::{
    IEnumTfDisplayAttributeInfo, IEnumTfDisplayAttributeInfo_Impl, ITfDisplayAttributeInfo,
    ITfDisplayAttributeInfo_Impl, TF_ATTR_INPUT, TF_CT_COLORREF, TF_DA_COLOR, TF_DA_COLOR_0,
    TF_DISPLAYATTRIBUTE, TF_LS_DOT,
};
use windows::core::{BSTR, GUID, Result, implement};

use crate::apartment::Apartment;
use crate::guard::guarded;
use crate::ids::ATTRIBUTE_INPUT;

/// Blue, as 0x00BBGGRR.
const BLUE: COLORREF = COLORREF(0x00CE_6700);

#[implement(ITfDisplayAttributeInfo, Agile = false)]
struct Input {
    _state: Apartment<()>,
}

pub fn find(id: &GUID) -> Result<ITfDisplayAttributeInfo> {
    if *id == ATTRIBUTE_INPUT { Ok(input()) } else { Err(E_INVALIDARG.into()) }
}

fn input() -> ITfDisplayAttributeInfo {
    Input { _state: Apartment::new(()) }.into()
}

impl ITfDisplayAttributeInfo_Impl for Input_Impl {
    fn GetGUID(&self) -> Result<GUID> {
        Ok(ATTRIBUTE_INPUT)
    }
    fn GetDescription(&self) -> Result<BSTR> {
        guarded(|| Ok("おはぎー 入力中".into()))
    }
    fn GetAttributeInfo(&self, info: *mut TF_DISPLAYATTRIBUTE) -> Result<()> {
        guarded(|| {
            let blue = TF_DA_COLOR { r#type: TF_CT_COLORREF, Anonymous: TF_DA_COLOR_0 { cr: BLUE } };
            let look = TF_DISPLAYATTRIBUTE {
                crText: blue,
                lsStyle: TF_LS_DOT,
                crLine: blue,
                bAttr: TF_ATTR_INPUT,
                ..Default::default()
            };
            if info.is_null() {
                return Err(E_INVALIDARG.into());
            }
            // SAFETY: the caller's structure.
            unsafe { info.write(look) };
            Ok(())
        })
    }
    fn SetAttributeInfo(&self, _: *const TF_DISPLAYATTRIBUTE) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn Reset(&self) -> Result<()> {
        Ok(())
    }
}

/// A list of that one.
#[implement(IEnumTfDisplayAttributeInfo, Agile = false)]
struct All {
    given: Apartment<Cell<bool>>,
}

pub fn all() -> IEnumTfDisplayAttributeInfo {
    list(false)
}

fn list(given: bool) -> IEnumTfDisplayAttributeInfo {
    All { given: Apartment::new(Cell::new(given)) }.into()
}

impl IEnumTfDisplayAttributeInfo_Impl for All_Impl {
    fn Clone(&self) -> Result<IEnumTfDisplayAttributeInfo> {
        guarded(|| Ok(list(self.given.get()?.get())))
    }
    fn Next(&self, count: u32, items: *mut Option<ITfDisplayAttributeInfo>, fetched: *mut u32) -> Result<()> {
        guarded(|| {
            let give = count > 0 && !self.given.get()?.replace(true);
            // SAFETY: the caller's array of `count`, and a number that may be
            // left out.
            unsafe {
                if give {
                    items.write(Some(input()));
                }
                if !fetched.is_null() {
                    fetched.write(give.into());
                }
            }
            if u32::from(give) == count { Ok(()) } else { Err(S_FALSE.into()) }
        })
    }
    fn Reset(&self) -> Result<()> {
        guarded(|| {
            self.given.get()?.set(false);
            Ok(())
        })
    }
    fn Skip(&self, count: u32) -> Result<()> {
        guarded(|| if count > 0 && self.given.get()?.replace(true) { Err(S_FALSE.into()) } else { Ok(()) })
    }
}
