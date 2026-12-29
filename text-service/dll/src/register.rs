//! Adds Ohagey to Windows, and takes it out again.

use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Registry::HKEY_CLASSES_ROOT;
use windows::Win32::UI::Input::KeyboardAndMouse::HKL;
use windows::Win32::UI::TextServices::{
    CLSID_TF_CategoryMgr, CLSID_TF_InputProcessorProfiles, GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER,
    GUID_TFCAT_TIP_KEYBOARD, GUID_TFCAT_TIPCAP_COMLESS, GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
    GUID_TFCAT_TIPCAP_INPUTMODECOMPARTMENT, GUID_TFCAT_TIPCAP_SECUREMODE, GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
    GUID_TFCAT_TIPCAP_UIELEMENTENABLED, ITfCategoryMgr, ITfInputProcessorProfileMgr,
};
use windows::core::{GUID, HSTRING, PCWSTR, Result, h, w};

use crate::ids::{self, JAPANESE, PROFILE, SERVICE};
use crate::{module, registry};

const CATEGORIES: [GUID; 8] = [
    GUID_TFCAT_TIP_KEYBOARD,
    GUID_TFCAT_DISPLAYATTRIBUTEPROVIDER,
    // Applications that draw the candidates themselves.
    GUID_TFCAT_TIPCAP_UIELEMENTENABLED,
    // The sign-in screen and UAC.
    GUID_TFCAT_TIPCAP_SECUREMODE,
    GUID_TFCAT_TIPCAP_COMLESS,
    GUID_TFCAT_TIPCAP_INPUTMODECOMPARTMENT,
    // Store applications.
    GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
    GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
];

/// All of it, or none.
pub fn register() -> Result<()> {
    let registered = register_server().and_then(|()| register_profile()).and_then(|()| register_categories());
    if registered.is_err() {
        unregister();
    }
    registered
}

/// Goes on past what is not there.
pub fn unregister() {
    let _ = categories().map(|manager| {
        for category in &CATEGORIES {
            // SAFETY: valid identifiers.
            let _ = unsafe { manager.UnregisterCategory(&SERVICE, category, &SERVICE) };
        }
    });
    let _ = profiles().map(|manager| {
        // SAFETY: valid identifiers.
        let _ = unsafe { manager.UnregisterProfile(&SERVICE, JAPANESE, &PROFILE, 0) };
    });
    let _ = registry::delete_tree(HKEY_CLASSES_ROOT, &ids::service_key().into());
}

fn register_server() -> Result<()> {
    let key = ids::service_key();
    let server = HSTRING::from(format!("{key}\\InProcServer32"));
    let path = HSTRING::from(module::path()?.as_path());
    registry::set_string(HKEY_CLASSES_ROOT, &key.into(), PCWSTR::null(), &ids::NAME.into())?;
    registry::set_string(HKEY_CLASSES_ROOT, &server, PCWSTR::null(), &path)?;
    registry::set_string(HKEY_CLASSES_ROOT, &server, w!("ThreadingModel"), h!("Apartment"))
}

fn register_profile() -> Result<()> {
    let name: Vec<u16> = ids::NAME.encode_utf16().collect();
    let path = HSTRING::from(module::path()?.as_path());
    // Negative: a resource number rather than a position.
    let icon = -i32::from(ids::icon::OHAGEY);
    // SAFETY: valid identifiers and strings.
    unsafe {
        profiles()?.RegisterProfile(
            &SERVICE,
            JAPANESE,
            &PROFILE,
            &name,
            &path,
            icon as u32,
            HKL::default(),
            0,
            true,
            0,
        )
    }
}

fn register_categories() -> Result<()> {
    let manager = categories()?;
    CATEGORIES.iter().try_for_each(|category| {
        // SAFETY: valid identifiers.
        unsafe { manager.RegisterCategory(&SERVICE, category, &SERVICE) }
    })
}

fn profiles() -> Result<ITfInputProcessorProfileMgr> {
    // SAFETY: the caller, regsvr32, has started COM.
    unsafe { CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER) }
}

pub fn categories() -> Result<ITfCategoryMgr> {
    // SAFETY: as above, or TSF, which cannot run without COM.
    unsafe { CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER) }
}
