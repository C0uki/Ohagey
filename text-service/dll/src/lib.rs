//! The text service: the DLL that Windows loads into every application.

// The name of the crate is the name of the DLL, inside the file as well.
#![allow(non_snake_case)]

mod apartment;
mod appearance;
mod attributes;
mod bar;
mod document;
mod guard;
mod ids;
mod list;
mod mode;
mod painter;
mod popup;
mod register;
mod service;
mod surface;
mod typing;

use std::ffi::c_void;

use ohagey_client::{engine, log, module, registry};
use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_INVALIDARG, E_UNEXPECTED, S_FALSE, S_OK,
};
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl};
use windows::core::{BOOL, GUID, HRESULT, IUnknown, Interface, Ref, Result, implement};

use crate::guard::{guard, guarded};
use crate::module::Alive;

#[implement(IClassFactory, Agile = false)]
struct Factory {
    _alive: Alive,
}

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        interface: *const GUID,
        object: *mut *mut c_void,
    ) -> Result<()> {
        guarded(|| {
            if object.is_null() || interface.is_null() {
                return Err(E_INVALIDARG.into());
            }
            // SAFETY: checked, and the caller's to be written to.
            unsafe { object.write(std::ptr::null_mut()) };
            if outer.is_some() {
                return Err(CLASS_E_NOAGGREGATION.into());
            }
            // SAFETY: as above.
            unsafe { service::TextService::create().query(interface, object).ok() }
        })
    }
    fn LockServer(&self, lock: BOOL) -> Result<()> {
        guarded(|| {
            if lock.as_bool() {
                std::mem::forget(Alive::new());
            } else {
                // Undoes the one that was forgotten.
                Alive::release();
            }
            Ok(())
        })
    }
}

/// # Safety
/// Called by COM, or by TSF in its place.
#[unsafe(no_mangle)]
unsafe extern "system" fn DllGetClassObject(
    class: *const GUID,
    interface: *const GUID,
    object: *mut *mut c_void,
) -> HRESULT {
    guard(E_UNEXPECTED, || {
        if object.is_null() || class.is_null() || interface.is_null() {
            return E_INVALIDARG;
        }
        // SAFETY: checked, and the caller's.
        unsafe {
            object.write(std::ptr::null_mut());
            if *class != ids::SERVICE {
                return CLASS_E_CLASSNOTAVAILABLE;
            }
            IClassFactory::from(Factory { _alive: Alive::new() }).query(interface, object)
        }
    })
}

#[unsafe(no_mangle)]
extern "system" fn DllCanUnloadNow() -> HRESULT {
    guard(S_FALSE, || if module::in_use() { S_FALSE } else { S_OK })
}

#[unsafe(no_mangle)]
extern "system" fn DllRegisterServer() -> HRESULT {
    guarded(register::register).into()
}

#[unsafe(no_mangle)]
extern "system" fn DllUnregisterServer() -> HRESULT {
    guard(E_UNEXPECTED, || {
        register::unregister();
        S_OK
    })
}
