#![windows_subsystem = "windows"]

#[path = "../installed.rs"]
mod installed;
#[path = "../profile.rs"]
mod profile;
use profile::{CLASS, LANG, LEGACY_PROFILES, PROFILE};
use std::process::ExitCode;
use windows::{
    core::*,
    Win32::{
        Foundation::{E_FAIL, HANDLE, S_OK},
        Security::{CheckTokenMembership, PSID, SECURITY_MAX_SID_SIZE},
        System::{Com::*, LibraryLoader::*, Registry::*, StationsAndDesktops::*},
        UI::{Input::KeyboardAndMouse::HKL, TextServices::*},
    },
};

fn tip(class: GUID, profile: GUID) -> String {
    format!("0x{LANG:04X}:{{{class:?}}}{{{profile:?}}}")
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

unsafe fn profiles() -> Result<ITfInputProcessorProfiles> {
    CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)
}

unsafe fn check_enabled(list: &ITfInputProcessorProfiles) -> Result<()> {
    if list.GetLanguageProfileDescription(&CLASS, LANG, &PROFILE)? != profile::DISPLAY_NAME {
        return Err(E_FAIL.into());
    }
    list.IsEnabledLanguageProfile(&CLASS, LANG, &PROFILE)?.ok()
}

unsafe fn is_default(list: &ITfInputProcessorProfiles) -> Result<bool> {
    let mut class = GUID::zeroed();
    let mut profile = GUID::zeroed();
    list.GetDefaultLanguageProfile(LANG, &GUID_TFCAT_TIP_KEYBOARD, &mut class, &mut profile)?;
    Ok((class, profile) == (CLASS, PROFILE))
}

const ILOT_UNINSTALL: u32 = 1;
const SESSION: u32 =
    TF_IPPMF_FORSESSION | TF_IPPMF_ENABLEPROFILE | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE;
type InstallTip = unsafe extern "system" fn(PCWSTR, u32) -> BOOL;

#[derive(PartialEq, Debug, Clone, Copy)]
enum Action {
    Enable,
    Remove,
    Check,
    Cleanup,
}

fn operation(argument: &str) -> Option<Action> {
    match argument {
        "--enable" | "--repair" => Some(Action::Enable),
        "--remove" => Some(Action::Remove),
        "--check" => Some(Action::Check),
        "--cleanup" => Some(Action::Cleanup),
        _ => None,
    }
}

fn activated(hr: HRESULT) -> Result<()> {
    if hr == S_OK {
        Ok(())
    } else {
        Err(E_FAIL.into())
    }
}

unsafe fn switch_session(list: &ITfInputProcessorProfiles) -> Result<()> {
    let manager: ITfInputProcessorProfileMgr = list.cast()?;
    // windows-rs maps S_FALSE (disabled) to Ok, so keep the original HRESULT.
    activated((manager.vtable().ActivateProfile)(
        manager.as_raw(),
        TF_PROFILETYPE_INPUTPROCESSOR,
        LANG,
        &CLASS,
        &PROFILE,
        HKL::default(),
        SESSION,
    ))
}

unsafe fn legacy_enabled(list: &ITfInputProcessorProfiles, class: GUID, profile: GUID) -> bool {
    list.IsEnabledLanguageProfile(&class, LANG, &profile)
        .is_ok_and(|value| value.as_bool())
}

unsafe fn any_legacy_enabled(list: &ITfInputProcessorProfiles) -> bool {
    LEGACY_PROFILES
        .into_iter()
        .any(|(class, profile)| legacy_enabled(list, class, profile))
}

fn removable(active: &TF_INPUTPROCESSORPROFILE, default: bool, legacy: bool) -> bool {
    legacy
        && default
        && active.dwProfileType == TF_PROFILETYPE_INPUTPROCESSOR
        && (active.langid, active.clsid, active.guidProfile) == (LANG, CLASS, PROFILE)
}

fn remove_legacy(
    mut eligible: impl FnMut(GUID, GUID) -> Result<bool>,
    mut remove: impl FnMut(String) -> Result<()>,
) -> Result<()> {
    let mut result = Ok(());
    for (class, profile) in LEGACY_PROFILES {
        if eligible(class, profile)? {
            result = result.and(remove(tip(class, profile)));
        }
    }
    result
}

unsafe fn cleanup(list: &ITfInputProcessorProfiles, install: InstallTip) -> Result<()> {
    let manager: ITfInputProcessorProfileMgr = list.cast()?;
    remove_legacy(
        |class, profile| {
            check_enabled(list)?;
            let mut active = TF_INPUTPROCESSORPROFILE::default();
            manager.GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut active)?;
            Ok(removable(
                &active,
                is_default(list)?,
                legacy_enabled(list, class, profile),
            ))
        },
        |old| install(PCWSTR(HSTRING::from(old).as_ptr()), ILOT_UNINSTALL).ok(),
    )
}

unsafe fn cleanup_on_login(schedule: bool) -> Result<()> {
    let mut key = HKEY::default();
    RegCreateKeyExW(
        HKEY_CURRENT_USER,
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce"),
        None,
        PCWSTR::null(),
        REG_OPTION_NON_VOLATILE,
        KEY_SET_VALUE,
        None,
        &mut key,
        None,
    )
    .ok()?;
    let name = w!("JuLingRetireLegacyKeyboard");
    let result = if schedule {
        std::env::current_exe()
            .map_err(|_| Error::from(E_FAIL))
            .and_then(|path| {
                let path = path.to_str().ok_or(E_FAIL)?;
                let command = format!("\"{path}\" --cleanup");
                let data: Vec<u8> = command
                    .encode_utf16()
                    .chain([0])
                    .flat_map(u16::to_le_bytes)
                    .collect();
                RegSetValueExW(key, name, Some(0), REG_SZ, Some(&data)).ok()
            })
    } else {
        RegDeleteValueW(key, name).ok()
    };
    let _ = RegCloseKey(key);
    result
}

fn finish_switch(
    make_default: impl FnOnce() -> Result<()>,
    activate: impl FnOnce() -> Result<()>,
    schedule_cleanup: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let saved = make_default();
    activate()?;
    saved?;
    let _ = schedule_cleanup();
    Ok(())
}

unsafe fn configure(action: Action) -> Result<()> {
    let list = profiles()?;
    if action == Action::Check {
        return check_enabled(&list);
    }
    let module = LoadLibraryExW(w!("input.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
    let address = GetProcAddress(module, s!("InstallLayoutOrTip")).ok_or(E_FAIL)?;
    let install: InstallTip = std::mem::transmute(address);
    let current = HSTRING::from(tip(CLASS, PROFILE));
    let id = PCWSTR(current.as_ptr());
    match action {
        Action::Remove => {
            let _ = cleanup_on_login(false);
            let _ = remove_legacy(
                |_, _| Ok(true),
                |old| install(PCWSTR(HSTRING::from(old).as_ptr()), ILOT_UNINSTALL).ok(),
            );
            return install(id, ILOT_UNINSTALL).ok();
        }
        Action::Cleanup => return cleanup(&list, install),
        Action::Enable => (),
        Action::Check => unreachable!(),
    }
    let address = GetProcAddress(module, s!("SetDefaultLayoutOrTip")).ok_or(E_FAIL)?;
    let set_default: InstallTip = std::mem::transmute(address);
    install(id, 0).ok()?;
    check_enabled(&list)?;
    finish_switch(
        || {
            set_default(id, 0).ok()?;
            list.SetDefaultLanguageProfile(LANG, &CLASS, &PROFILE)?;
            if !is_default(&list)? {
                return Err(E_FAIL.into());
            }
            Ok(())
        },
        || switch_session(&list),
        || {
            if any_legacy_enabled(&list) {
                cleanup_on_login(true)?;
            }
            Ok(())
        },
    )
}

unsafe fn run(action: Action) -> Result<()> {
    desktop_user()?;
    CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    let result = configure(action);
    CoUninitialize();
    result
}

fn main() -> ExitCode {
    let argument = std::env::args().nth(1).unwrap_or_default();
    let Some(action) = operation(&argument) else {
        return ExitCode::FAILURE;
    };
    let success = unsafe { run(action) }.is_ok();
    if argument == "--repair" {
        use windows::Win32::UI::WindowsAndMessaging::*;
        if success {
            if let Some(tray) = installed::current_tool("JuLingTray") {
                let _ = std::process::Command::new(&tray)
                    .arg("--replace")
                    .current_dir(tray.parent().unwrap())
                    .spawn();
            }
        }
        let (message, icon) = if success {
            (w!("已要求 Windows 切換到新版句翎。請點回輸入框，若仍是舊版，請按 Win + 空白鍵選擇灰色「注」的句翎注音。\n右鍵點工作列右下角通知區的橘色「句」可開啟選單。沒看到時請展開隱藏圖示。"), MB_ICONINFORMATION)
        } else {
            (
                w!("無法確認切換。請按 Win + 空白鍵選句翎，或到「句翎設定」查看診斷。"),
                MB_ICONWARNING,
            )
        };
        unsafe {
            MessageBoxW(None, message, w!("切換新版句翎"), icon | MB_OK);
        }
    }
    if success {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[test]
fn default_and_activation_are_independent_and_cleanup_is_optional() {
    use std::cell::Cell;
    for (save, activate) in [(true, false), (false, true), (false, false), (true, true)] {
        let stage = Cell::new(0);
        let result = finish_switch(
            || {
                stage.set(1);
                save.then_some(()).ok_or_else(|| E_FAIL.into())
            },
            || {
                assert_eq!(stage.get(), 1);
                stage.set(2);
                activate.then_some(()).ok_or_else(|| E_FAIL.into())
            },
            || {
                stage.set(3);
                Err(E_FAIL.into())
            },
        );
        assert_eq!(stage.get(), if save && activate { 3 } else { 2 });
        assert_eq!(result.is_ok(), save && activate);
    }
}

#[test]
fn only_explicit_actions_and_session_activation() {
    assert_eq!(operation("--enable"), Some(Action::Enable));
    assert_eq!(operation("--repair"), Some(Action::Enable));
    assert_eq!(operation("--remove"), Some(Action::Remove));
    assert_eq!(operation("--check"), Some(Action::Check));
    assert_eq!(operation("--cleanup"), Some(Action::Cleanup));
    assert_eq!(operation(""), None);
    assert_eq!(SESSION, 0x20000005);
    assert!(activated(S_OK).is_ok());
    assert!(activated(windows::Win32::Foundation::S_FALSE).is_err());
    assert!(activated(E_FAIL).is_err());
}

#[test]
fn migration_distinguishes_old_and_new_tip() {
    assert_eq!(
        tip(CLASS, PROFILE),
        "0x0404:{19FDAA14-4076-4630-B428-FFE91A041AC3}{1A42ECF0-1830-4909-82B8-778F69008FA8}"
    );
    let expected = [
        "0x0404:{42ECA834-94C9-4FFE-801B-1A8CB4046C6C}{DF580C69-45A2-4ACC-A42E-E5707D1933AF}",
        "0x0404:{8BF77CCA-4F46-4B48-A3AF-28A42A7DF711}{B187A974-B757-4150-8886-2DE4C85C3817}",
    ];
    let mut removed = Vec::new();
    let result = remove_legacy(
        |_, _| Ok(true),
        |old| {
            removed.push(old);
            Err(E_FAIL.into())
        },
    );
    assert!(result.is_err());
    assert_eq!(removed, expected);
    let mut active = TF_INPUTPROCESSORPROFILE {
        dwProfileType: TF_PROFILETYPE_INPUTPROCESSOR,
        langid: LANG,
        clsid: CLASS,
        guidProfile: PROFILE,
        ..Default::default()
    };
    assert!(removable(&active, true, true));
    assert!(!removable(&active, false, true));
    assert!(!removable(&active, true, false));
    for (i, (class, profile)) in LEGACY_PROFILES.into_iter().enumerate() {
        removed.clear();
        remove_legacy(
            |c, p| Ok(removable(&active, true, (c, p) == (class, profile))),
            |old| {
                removed.push(old);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(removed, [expected[i]]);
        active.clsid = class;
        assert!(!removable(&active, true, true));
        active.clsid = CLASS;
        active.guidProfile = profile;
        assert!(!removable(&active, true, true));
        active.guidProfile = PROFILE;
    }
    active.langid = 0x409;
    assert!(!removable(&active, true, true));
}

#[test]
#[ignore = "read-only probe of the current desktop"]
fn read_active_keyboard() -> Result<()> {
    unsafe {
        desktop_user()?;
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let list = profiles()?;
        let manager: ITfInputProcessorProfileMgr = list.cast()?;
        let mut active = TF_INPUTPROCESSORPROFILE::default();
        manager.GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut active)?;
        println!(
            "Active language {:04X}, legacy enabled {}",
            active.langid,
            any_legacy_enabled(&list)
        );
        assert_ne!(active.langid, 0);
        drop(manager);
        drop(list);
        CoUninitialize();
    }
    Ok(())
}
