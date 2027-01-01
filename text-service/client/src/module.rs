//! This DLL itself: where it is, and whether it can be unloaded.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use windows::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, HMODULE, MAX_PATH};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW,
    GetModuleHandleExW,
};
use windows::core::{PCWSTR, Result};

static LIVE: AtomicUsize = AtomicUsize::new(0);

/// Keeps the DLL loaded. Every COM object holds one.
pub struct Alive(());

impl Alive {
    #[expect(clippy::new_without_default, reason = "one that nobody asked for would keep the DLL loaded")]
    pub fn new() -> Self {
        LIVE.fetch_add(1, Ordering::Relaxed);
        Self(())
    }

    /// Undoes one that was forgotten.
    pub fn release() {
        LIVE.fetch_sub(1, Ordering::Release);
    }
}

impl Drop for Alive {
    fn drop(&mut self) {
        Self::release();
    }
}

pub fn in_use() -> bool {
    LIVE.load(Ordering::Acquire) != 0
}

pub fn handle() -> Result<HMODULE> {
    let mut module = HMODULE::default();
    let inside = PCWSTR((&raw const LIVE).cast());
    let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    // SAFETY: with FROM_ADDRESS the "name" is any address in the module.
    unsafe { GetModuleHandleExW(flags, inside, &mut module)? };
    Ok(module)
}

pub fn path() -> Result<PathBuf> {
    let mut path = [0; MAX_PATH as usize];
    // SAFETY: a live module, and a buffer whose length is passed along.
    let length = unsafe { GetModuleFileNameW(Some(handle()?), &mut path) } as usize;
    if length == 0 || length == path.len() {
        return Err(ERROR_BUFFER_OVERFLOW.into());
    }
    Ok(OsString::from_wide(&path[..length]).into())
}

/// A file installed next to this one (decision 0033).
pub fn beside(name: &str) -> Result<PathBuf> {
    Ok(path()?.with_file_name(name))
}
