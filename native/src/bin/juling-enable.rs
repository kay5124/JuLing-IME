#![windows_subsystem = "windows"]

#[path = "../profile.rs"]
mod profile;
use profile::{CLASS, LANG, PROFILE};
use std::process::ExitCode;
use windows::{
    core::*,
    Win32::{
        Foundation::{E_FAIL, HANDLE},
        Security::{CheckTokenMembership, PSID, SECURITY_MAX_SID_SIZE},
        System::{Com::*, LibraryLoader::*, StationsAndDesktops::*},
        UI::TextServices::*,
    },
};

fn tip() -> String {
    format!("0x{LANG:04X}:{{{CLASS:?}}}{{{PROFILE:?}}}")
}

// An already-elevated updater can run under another administrator's account.
unsafe fn desktop_user() -> Result<()> {
    let mut sid = [0u32; SECURITY_MAX_SID_SIZE as usize / 4];
    let mut size = 0;
    GetUserObjectInformationW(
        HANDLE(GetProcessWindowStation()?.0),
        UOI_USER_SID,
        Some(sid.as_mut_ptr().cast()),
        SECURITY_MAX_SID_SIZE,
        Some(&mut size),
    )?;
    if size == 0 {
        return Err(E_FAIL.into());
    }
    let mut present = BOOL::default();
    CheckTokenMembership(None, PSID(sid.as_mut_ptr().cast()), &mut present)?;
    present.ok()
}

unsafe fn check_enabled() -> Result<()> {
    let profiles: ITfInputProcessorProfiles =
        CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
    let name = profiles.GetLanguageProfileDescription(&CLASS, LANG, &PROFILE)?;
    if name != profile::DISPLAY_NAME {
        return Err(E_FAIL.into());
    }
    profiles
        .IsEnabledLanguageProfile(&CLASS, LANG, &PROFILE)?
        .ok()
}

unsafe fn run(enable: bool) -> Result<()> {
    desktop_user()?;
    let module = LoadLibraryExW(w!("input.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
    let address = GetProcAddress(module, s!("InstallLayoutOrTip")).ok_or(E_FAIL)?;
    if enable {
        type InstallTip = unsafe extern "system" fn(PCWSTR, u32) -> BOOL;
        let install: InstallTip = std::mem::transmute(address);
        // Zero adds only this TIP, without clearing layouts or changing the default.
        install(PCWSTR(HSTRING::from(tip()).as_ptr()), 0).ok()?;
    }
    CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    let result = check_enabled();
    CoUninitialize();
    result
}

fn main() -> ExitCode {
    let enable = match std::env::args().nth(1).as_deref() {
        Some("--enable") => true,
        Some("--check") => false,
        _ => return ExitCode::FAILURE,
    };
    if unsafe { run(enable) }.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[test]
fn upgrade_keeps_the_original_tip() {
    assert_eq!(
        tip(),
        "0x0404:{8BF77CCA-4F46-4B48-A3AF-28A42A7DF711}{B187A974-B757-4150-8886-2DE4C85C3817}"
    );
}
