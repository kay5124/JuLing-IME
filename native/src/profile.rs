use windows::core::GUID;

pub const DISPLAY_NAME: &str = "句翎注音";
pub const LANG: u16 = 0x0404;
// Rotate this pair for incompatible in-process shell changes, not engine updates.
pub const CLASS: GUID = GUID::from_u128(0x42eca834_94c9_4ffe_801b_1a8cb4046c6c);
pub const PROFILE: GUID = GUID::from_u128(0xdf580c69_45a2_4acc_a42e_e5707d1933af);
pub const LEGACY_CLASS: GUID = GUID::from_u128(0x8bf77cca_4f46_4b48_a3af_28a42a7df711);
