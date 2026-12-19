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

unsafe fn check_enabled(make_default: bool) -> Result<()> {
    let profiles: ITfInputProcessorProfiles =
        CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
    let name = profiles.GetLanguageProfileDescription(&CLASS, LANG, &PROFILE)?;
    if name != profile::DISPLAY_NAME {
        return Err(E_FAIL.into());
    }
    profiles
        .IsEnabledLanguageProfile(&CLASS, LANG, &PROFILE)?
        .ok()?;
    if make_default {
        profiles.SetDefaultLanguageProfile(LANG, &CLASS, &PROFILE)?;
        let mut class = GUID::zeroed();
        let mut profile = GUID::zeroed();
        profiles.GetDefaultLanguageProfile(
            LANG,
            &GUID_TFCAT_TIP_KEYBOARD,
            &mut class,
            &mut profile,
        )?;
        if (class, profile) != (CLASS, PROFILE) {
            return Err(E_FAIL.into());
        }
    }
    Ok(())
}

const ILOT_UNINSTALL: u32 = 1;
const ILOT_DEFPROFILE: u32 = 2;

fn operation(argument: &str) -> Option<Option<u32>> {
    match argument {
        "--enable" => Some(Some(ILOT_DEFPROFILE)),
        "--remove" => Some(Some(ILOT_UNINSTALL)),
        "--check" => Some(None),
        _ => None,
    }
}

unsafe fn run(operation: Option<u32>) -> Result<()> {
    desktop_user()?;
    let module = LoadLibraryExW(w!("input.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
    let address = GetProcAddress(module, s!("InstallLayoutOrTip")).ok_or(E_FAIL)?;
    if let Some(flags) = operation {
        type InstallTip = unsafe extern "system" fn(PCWSTR, u32) -> BOOL;
        let install: InstallTip = std::mem::transmute(address);
        let id = HSTRING::from(tip());
        install(PCWSTR(id.as_ptr()), flags).ok()?;
        if flags == ILOT_UNINSTALL {
            return Ok(());
        }
        let address = GetProcAddress(module, s!("SetDefaultLayoutOrTip")).ok_or(E_FAIL)?;
        let set_default: InstallTip = std::mem::transmute(address);
        set_default(PCWSTR(id.as_ptr()), 0).ok()?;
    }
    CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    let result = check_enabled(operation == Some(ILOT_DEFPROFILE));
    CoUninitialize();
    result
}

fn main() -> ExitCode {
    let Some(action) = std::env::args().nth(1).and_then(|arg| operation(&arg)) else {
        return ExitCode::FAILURE;
    };
    if unsafe { run(action) }.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[test]
fn only_changes_the_selected_profile() {
    assert_eq!(operation("--enable"), Some(Some(2)));
    assert_eq!(operation("--remove"), Some(Some(1)));
    assert_eq!(operation("--check"), Some(None));
    assert_eq!(operation(""), None);
}

#[test]
fn upgrade_keeps_the_original_tip() {
    assert_eq!(
        tip(),
        "0x0404:{8BF77CCA-4F46-4B48-A3AF-28A42A7DF711}{B187A974-B757-4150-8886-2DE4C85C3817}"
    );
}
