//! What identifies us to Windows. Changing any of these makes a different
//! input method, which every user would have to add again.

use windows::core::GUID;

pub const NAME: &str = "おはぎー";
pub const JAPANESE: u16 = 0x0411;

pub const SERVICE: GUID = GUID::from_u128(0xd2291a80_84d8_4641_9ab2_bdd1472c846b);
pub const PROFILE: GUID = GUID::from_u128(0x83955c0e_2c09_47a5_bcf3_f2b98e11ee8b);

/// Whether Shift+Space has turned full-width input on.
pub const FULL_WIDTH: GUID = GUID::from_u128(0x101011c5_cf72_4f0c_a515_153019593f10);

pub const KEY_MODE: GUID = GUID::from_u128(0x4b62b54b_f828_43b5_9095_a96df9cbdf38);
pub const KEY_WIDTH: GUID = GUID::from_u128(0x5a08d6c4_4563_4e46_8ddb_65e75c4e73a3);

pub const BUTTON_WIDTH: GUID = GUID::from_u128(0x6a11d9de_46db_455b_a257_2eb615746bf4);

/// How text looks while it is being typed.
pub const ATTRIBUTE_INPUT: GUID = GUID::from_u128(0x4c802e2c_8140_4436_a5e5_f7c544ebc9cd);

pub const CANDIDATE_LIST: GUID = GUID::from_u128(0x84b0749f_8de7_4732_907a_3bcb150a01a8);

/// Icons in resources/ohagey.rc.
pub mod icon {
    pub const OHAGEY: u16 = 12;
    pub const KANA: u16 = 21;
    pub const LATIN: u16 = 22;
    pub const FULL_WIDTH: u16 = 24;
    pub const HALF_WIDTH: u16 = 25;
    pub const KANA_DARK: u16 = 29;
    pub const LATIN_DARK: u16 = 30;
}

/// `{D2291A80-…}`, as the registry spells it.
pub fn service_key() -> String {
    format!("CLSID\\{{{SERVICE:?}}}")
}
