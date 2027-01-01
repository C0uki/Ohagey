//! The little of the registry that the text service uses.

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_DWORD, RegCloseKey,
    RegCreateKeyExW, RegDeleteTreeW, RegGetValueW, RegSetValueExW,
};
use windows::core::{HSTRING, PCWSTR, Result};

pub fn user_dword(key: PCWSTR, name: PCWSTR) -> Option<u32> {
    let mut value = 0u32;
    let mut size = size_of_val(&value) as u32;
    // SAFETY: RRF_RT_REG_DWORD writes four bytes, which is what `value` has.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            name,
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    };
    (result == ERROR_SUCCESS).then_some(value)
}

/// Makes the key if it is not there. A null `name` is the key's own value.
pub fn set_string(root: HKEY, key: &HSTRING, name: PCWSTR, value: &HSTRING) -> Result<()> {
    let mut opened = HKEY::default();
    let bytes: Vec<u8> = value.iter().chain(&[0]).flat_map(|unit| unit.to_le_bytes()).collect();
    // SAFETY: the key is closed on the way out, and the value ends in a zero.
    unsafe {
        RegCreateKeyExW(
            root,
            key,
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut opened,
            None,
        )
        .ok()?;
        let written = RegSetValueExW(opened, name, None, REG_SZ, Some(&bytes));
        let _ = RegCloseKey(opened);
        written.ok()
    }
}

pub fn delete_tree(root: HKEY, key: &HSTRING) -> Result<()> {
    // SAFETY: valid strings.
    unsafe { RegDeleteTreeW(root, key).ok() }
}
