use windows::core::GUID;

pub const DISPLAY_NAME: &str = "句翎注音";
pub const LANG: u16 = 0x0404;
// Rotate this pair for incompatible in-process shell changes, not engine updates.
pub const CLASS: GUID = GUID::from_u128(0x19fdaa14_4076_4630_b428_ffe91a041ac3);
pub const PROFILE: GUID = GUID::from_u128(0x1a42ecf0_1830_4909_82b8_778f69008fa8);
pub const LEGACY_PROFILES: [(GUID, GUID); 2] = [
    (
        GUID::from_u128(0x42eca834_94c9_4ffe_801b_1a8cb4046c6c),
        GUID::from_u128(0xdf580c69_45a2_4acc_a42e_e5707d1933af),
    ),
    (
        GUID::from_u128(0x8bf77cca_4f46_4b48_a3af_28a42a7df711),
        GUID::from_u128(0xb187a974_b757_4150_8886_2de4c85c3817),
    ),
];
