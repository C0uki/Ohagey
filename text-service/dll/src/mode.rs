//! あ or A, and full width or not.
//!
//! Windows keeps these in *compartments*, where applications and other input
//! methods can read and change them too. あ/A is in two of them: whether the
//! keyboard is open, and the native bit of the conversion mode. A change to
//! either is copied to the other.

use windows::Win32::System::Variant::{VARIANT, VT_I4};
use windows::Win32::UI::TextServices::{
    GUID_COMPARTMENT_EMPTYCONTEXT, GUID_COMPARTMENT_KEYBOARD_DISABLED,
    GUID_COMPARTMENT_KEYBOARD_INPUTMODE_CONVERSION, GUID_COMPARTMENT_KEYBOARD_OPENCLOSE, ITfCompartmentMgr,
    ITfThreadMgr, TF_CONVERSIONMODE_FULLSHAPE, TF_CONVERSIONMODE_NATIVE,
};
use windows::core::{GUID, Interface, Result};

use crate::ids::FULL_WIDTH;
use crate::log::log;

pub const OPEN: GUID = GUID_COMPARTMENT_KEYBOARD_OPENCLOSE;
const CONVERSION: GUID = GUID_COMPARTMENT_KEYBOARD_INPUTMODE_CONVERSION;

/// The ones to listen to.
pub const WATCHED: [GUID; 3] = [OPEN, CONVERSION, FULL_WIDTH];

pub struct Mode {
    threads: ITfThreadMgr,
    compartments: ITfCompartmentMgr,
    client: u32,
}

// SAFETY, for every `unsafe` below: live objects and valid identifiers.
impl Mode {
    pub fn new(threads: &ITfThreadMgr, client: u32) -> Result<Self> {
        Ok(Self { threads: threads.clone(), compartments: threads.cast()?, client })
    }

    pub fn compartments(&self) -> &ITfCompartmentMgr {
        &self.compartments
    }

    /// Nothing if nobody has set it. That is not the same as zero, which for
    /// the conversion mode means A.
    fn read(&self, id: &GUID) -> Option<u32> {
        let value =
            unsafe { self.compartments.GetCompartment(id).and_then(|compartment| compartment.GetValue()) };
        let value = value.ok().filter(|value| value.vt() == VT_I4)?;
        Some(unsafe { value.Anonymous.Anonymous.Anonymous.lVal } as u32)
    }

    fn write(&self, id: &GUID, value: u32) {
        let value = VARIANT::from(value as i32);
        let written = unsafe {
            self.compartments
                .GetCompartment(id)
                .and_then(|compartment| compartment.SetValue(self.client, &value))
        };
        if let Err(error) = written {
            log!("mode: not written, {}", error.code());
        }
    }

    pub fn is_on(&self, id: &GUID) -> bool {
        self.read(id).is_some_and(|value| value != 0)
    }

    pub fn toggle(&self, id: &GUID) {
        self.write(id, u32::from(!self.is_on(id)));
    }

    fn copy(&self, from: bool, id: &GUID) {
        if self.is_on(id) != from {
            self.write(id, u32::from(from));
        }
    }

    /// Whether there is nowhere to type.
    pub fn is_disabled(&self) -> bool {
        let document = unsafe { self.threads.GetFocus().and_then(|document| document.GetTop()) };
        document.is_err()
            || self.is_on(&GUID_COMPARTMENT_KEYBOARD_DISABLED)
            || self.is_on(&GUID_COMPARTMENT_EMPTYCONTEXT)
    }

    /// Every application starts in あ. Before anyone listens, or the first
    /// write would be copied over the second (decision 0033).
    pub fn start(&self) {
        let conversion = self.read(&CONVERSION).unwrap_or(0);
        self.write(&CONVERSION, (conversion | TF_CONVERSIONMODE_NATIVE) & !TF_CONVERSIONMODE_FULLSHAPE);
        self.write(&OPEN, 1);
        self.write(&FULL_WIDTH, 0);
    }

    pub fn changed(&self, id: &GUID) {
        match *id {
            CONVERSION => self.follow_conversion(),
            OPEN => {
                self.set_conversion(TF_CONVERSIONMODE_NATIVE, self.is_on(&OPEN));
                // In A the engine is never asked, which in both logs looks
                // exactly like an IME that is broken.
                log!("mode: open {}, conversion {:X?}", self.is_on(&OPEN), self.read(&CONVERSION));
            }
            FULL_WIDTH => self.set_conversion(TF_CONVERSIONMODE_FULLSHAPE, self.is_on(&FULL_WIDTH)),
            _ => {}
        }
    }

    pub fn follow_conversion(&self) {
        if let Some(conversion) = self.read(&CONVERSION) {
            self.copy(conversion & TF_CONVERSIONMODE_FULLSHAPE != 0, &FULL_WIDTH);
            self.copy(conversion & TF_CONVERSIONMODE_NATIVE != 0, &OPEN);
        }
    }

    fn set_conversion(&self, bit: u32, on: bool) {
        let before = self.read(&CONVERSION).unwrap_or(0);
        let after = if on { before | bit } else { before & !bit };
        if after != before {
            self.write(&CONVERSION, after);
        }
    }

    pub fn stop(&self) {
        let _ = unsafe { self.compartments.ClearCompartment(self.client, &FULL_WIDTH) };
    }
}
