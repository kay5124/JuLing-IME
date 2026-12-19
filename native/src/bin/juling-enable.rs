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

unsafe fn check_enabled(list: &ITfInputProcessorProfiles) -> Result<Keyboards> {
    if list.GetLanguageProfileDescription(&CLASS, LANG, &PROFILE)? != profile::DISPLAY_NAME {
        return Err(E_FAIL.into());
    }
    let keys = Keyboards::read(list)?;
    if !keys.current {
        return Err(E_FAIL.into());
    }
    Ok(keys)
}

unsafe fn default_pair(list: &ITfInputProcessorProfiles) -> Result<(GUID, GUID)> {
    let mut class = GUID::zeroed();
    let mut profile = GUID::zeroed();
    list.GetDefaultLanguageProfile(LANG, &GUID_TFCAT_TIP_KEYBOARD, &mut class, &mut profile)?;
    Ok((class, profile))
}

unsafe fn is_default(list: &ITfInputProcessorProfiles) -> Result<bool> {
    Ok(default_pair(list)? == (CLASS, PROFILE))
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
    Resume(usize),
}

const RESUME: [&str; LEGACY_PROFILES.len()] = ["--resume-0", "--resume-1"];

fn retry_argument(previous: Option<(GUID, GUID)>) -> &'static str {
    LEGACY_PROFILES
        .iter()
        .position(|pair| Some(*pair) == previous)
        .map_or("--cleanup", |i| RESUME[i])
}

fn operation(argument: &str) -> Option<Action> {
    match argument {
        "--enable" | "--repair" => Some(Action::Enable),
        "--remove" => Some(Action::Remove),
        "--check" => Some(Action::Check),
        "--cleanup" => Some(Action::Cleanup),
        _ => RESUME
            .iter()
            .position(|arg| *arg == argument)
            .map(Action::Resume),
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

#[derive(Default, Debug, Clone, Copy, PartialEq)]
struct Keyboards {
    current: bool,
    legacy: [bool; LEGACY_PROFILES.len()],
}

impl Keyboards {
    fn can_resume(self, i: usize, current_default: (GUID, GUID)) -> bool {
        self.current && self.legacy[i] && LEGACY_PROFILES[i] == current_default
    }

    fn observe(&mut self, row: &TF_INPUTPROCESSORPROFILE) {
        if row.dwProfileType != TF_PROFILETYPE_INPUTPROCESSOR
            || row.langid != LANG
            || row.dwFlags & TF_IPP_FLAG_ENABLED == 0
        {
            return;
        }
        let pair = (row.clsid, row.guidProfile);
        if pair == (CLASS, PROFILE) {
            self.current = true;
        } else if let Some(i) = LEGACY_PROFILES.iter().position(|p| *p == pair) {
            self.legacy[i] = true;
        }
    }

    unsafe fn read(list: &ITfInputProcessorProfiles) -> Result<Self> {
        let manager: ITfInputProcessorProfileMgr = list.cast()?;
        let enumerator = manager.EnumProfiles(LANG)?;
        let mut keyboards = Self::default();
        loop {
            let mut row = [TF_INPUTPROCESSORPROFILE::default()];
            let mut fetched = 0;
            enumerator.Next(&mut row, &mut fetched)?;
            if fetched == 0 {
                return Ok(keyboards);
            }
            keyboards.observe(&row[0]);
        }
    }

    fn ensure_current(self, is_default: bool) -> Result<Self> {
        if self.current && is_default {
            Ok(self)
        } else {
            Err(E_FAIL.into())
        }
    }
}

const STILL_LISTED: HRESULT = HRESULT::from_win32(windows::Win32::Foundation::ERROR_RETRY.0);

fn retire_old_keyboards(
    mut checked: impl FnMut() -> Result<Keyboards>,
    mut remove: impl FnMut(String) -> Result<()>,
) -> Result<()> {
    let mut keys = checked()?;
    for (i, (class, profile)) in LEGACY_PROFILES.into_iter().enumerate() {
        if keys.legacy[i] {
            // Windows 可能先回成功但清單未變，也可能另一份修復已先移除。
            let _ = remove(tip(class, profile));
            keys = checked()?;
        }
    }
    if keys.legacy.contains(&true) {
        return Err(STILL_LISTED.into());
    }
    Ok(())
}

// Windows can publish a changed profile after its setter has already returned.
// Retry only reads. Never repeat a write over a user's subsequent selection.
fn wait_for<T>(mut read: impl FnMut() -> Result<T>, mut pause: impl FnMut()) -> Result<T> {
    for _ in 0..30 {
        if let Ok(value) = read() {
            return Ok(value);
        }
        pause();
    }
    read()
}

fn pause() {
    std::thread::sleep(std::time::Duration::from_millis(100));
}

unsafe fn confirmed() -> Result<Keyboards> {
    let list = profiles()?;
    check_enabled(&list)?.ensure_current(is_default(&list)?)
}

unsafe fn cleanup(install: InstallTip) -> Result<()> {
    retire_old_keyboards(
        || wait_for(|| confirmed(), pause),
        |old| install(PCWSTR(HSTRING::from(old).as_ptr()), ILOT_UNINSTALL).ok(),
    )
    .or_else(|error| {
        if error.code() != STILL_LISTED {
            return Err(error);
        }
        wait_for(
            || {
                if confirmed()?.legacy.contains(&true) {
                    return Err(E_FAIL.into());
                }
                Ok(())
            },
            pause,
        )
    })
}

unsafe fn cleanup_on_login(schedule: bool, previous: Option<(GUID, GUID)>) -> Result<()> {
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
                let command = format!("\"{path}\" {}", retry_argument(previous));
                let data: Vec<u8> = command
                    .encode_utf16()
                    .chain([0])
                    .flat_map(u16::to_le_bytes)
                    .collect();
                RegSetValueExW(key, name, Some(0), REG_SZ, Some(&data)).ok()
            })
    } else {
        match RegDeleteValueW(key, name) {
            windows::Win32::Foundation::ERROR_FILE_NOT_FOUND => Ok(()),
            status => status.ok(),
        }
    };
    let _ = RegCloseKey(key);
    result
}

fn finish_switch(
    make_default: impl FnOnce() -> Result<()>,
    activate: impl FnOnce() -> Result<()>,
    cleanup_now: impl FnOnce() -> Result<()>,
) -> Result<()> {
    if let Err(error) = make_default() {
        eprintln!("設定預設鍵盤回報 {:?}，將查核實際狀態", error.code());
    }
    let switched = activate();
    cleanup_now()?;
    switched
}

fn finish_cleanup(result: Result<()>, schedule: impl FnOnce(bool) -> Result<()>) -> Result<()> {
    let _ = schedule(result.is_err());
    result
}

unsafe fn configure(action: Action) -> Result<()> {
    if action == Action::Check {
        return check_enabled(&profiles()?).map(|_| ());
    }
    let module = LoadLibraryExW(w!("input.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
    let address = GetProcAddress(module, s!("InstallLayoutOrTip")).ok_or(E_FAIL)?;
    let install: InstallTip = std::mem::transmute(address);
    let current = HSTRING::from(tip(CLASS, PROFILE));
    let id = PCWSTR(current.as_ptr());
    match action {
        Action::Remove => {
            let _ = cleanup_on_login(false, None);
            for (class, profile) in LEGACY_PROFILES {
                let old = HSTRING::from(tip(class, profile));
                let _ = install(PCWSTR(old.as_ptr()), ILOT_UNINSTALL);
            }
            return install(id, ILOT_UNINSTALL).ok();
        }
        Action::Cleanup => return cleanup(install),
        Action::Enable | Action::Resume(_) => (),
        Action::Check => unreachable!(),
    }
    let address = GetProcAddress(module, s!("SetDefaultLayoutOrTip")).ok_or(E_FAIL)?;
    let set_default: InstallTip = std::mem::transmute(address);
    let previous = default_pair(&profiles()?).ok();
    if action == Action::Enable && !Keyboards::read(&profiles()?)?.current {
        let _ = install(id, 0);
    }
    let ready = wait_for(|| check_enabled(&profiles()?), pause);
    if let Action::Resume(i) = action {
        if !ready?.can_resume(i, default_pair(&profiles()?)?) {
            return cleanup(install);
        }
    } else if let Err(error) = ready {
        eprintln!("未確認新版鍵盤啟用 {:?}", error.code());
        return finish_cleanup(Err(error), |retry| cleanup_on_login(retry, previous));
    }
    finish_switch(
        || {
            let primary = set_default(id, 0).ok();
            profiles()?.SetDefaultLanguageProfile(LANG, &CLASS, &PROFILE)?;
            primary
        },
        || switch_session(&profiles()?),
        || {
            let result = cleanup(install);
            if action == Action::Enable {
                finish_cleanup(result, |retry| cleanup_on_login(retry, None))
            } else {
                result
            }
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
    let result = unsafe { run(action) };
    if let Err(error) = &result {
        eprintln!("鍵盤操作 {action:?} 失敗 {:?}", error.code());
    }
    let success = result.is_ok();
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
            (w!("句翎已啟用，已確認舊版鍵盤不在清單中。\n按 Win + 空白鍵可選擇灰色「注」的句翎注音。右鍵點橘色「句」可開啟選單。"), MB_ICONINFORMATION)
        } else {
            (
                w!("Windows 尚未確認鍵盤切換或舊版清理。請按 Win + 空白鍵選灰色「注」的句翎注音，再執行「切換新版句翎」。"),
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
fn login_retry_only_follows_cleanup_failure_and_cannot_change_the_result() {
    for failed in [true, false] {
        let result = if failed { Err(E_FAIL.into()) } else { Ok(()) };
        let mut recorded = None;
        let outcome = finish_cleanup(result, |retry| {
            recorded = Some(retry);
            Err(windows::Win32::Foundation::E_ACCESSDENIED.into())
        });
        assert_eq!(recorded, Some(failed));
        assert_eq!(outcome.err().map(|e| e.code()), failed.then_some(E_FAIL));
    }
}

#[test]
fn verified_default_allows_cleanup_even_when_session_switch_fails() {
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
        assert_eq!(stage.get(), 3);
        assert!(result.is_err());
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
fn cleanup_does_not_require_switching_away_from_an_unrelated_keyboard() {
    use std::cell::Cell;
    let mut keys = Keyboards::default();
    for (class, profile) in [(CLASS, PROFILE), LEGACY_PROFILES[0], LEGACY_PROFILES[1]] {
        keys.observe(&TF_INPUTPROCESSORPROFILE {
            dwProfileType: TF_PROFILETYPE_INPUTPROCESSOR,
            langid: LANG,
            clsid: class,
            guidProfile: profile,
            dwFlags: TF_IPP_FLAG_ENABLED,
            ..Default::default()
        });
    }
    for language in [0x0409, LANG] {
        keys.observe(&TF_INPUTPROCESSORPROFILE {
            dwProfileType: TF_PROFILETYPE_INPUTPROCESSOR,
            langid: language,
            clsid: GUID::from_u128(0x1122),
            guidProfile: GUID::from_u128(0x3344),
            dwFlags: TF_IPP_FLAG_ENABLED | TF_IPP_FLAG_ACTIVE,
            ..Default::default()
        });
    }
    assert_eq!(keys.legacy, [true, true]);
    assert!(keys.current);
    assert_eq!(
        tip(CLASS, PROFILE),
        "0x0404:{19FDAA14-4076-4630-B428-FFE91A041AC3}{1A42ECF0-1830-4909-82B8-778F69008FA8}"
    );
    let expected = [
        "0x0404:{42ECA834-94C9-4FFE-801B-1A8CB4046C6C}{DF580C69-45A2-4ACC-A42E-E5707D1933AF}",
        "0x0404:{8BF77CCA-4F46-4B48-A3AF-28A42A7DF711}{B187A974-B757-4150-8886-2DE4C85C3817}",
    ];
    for present in [[true, true], [false, true], [true, false], [false, false]] {
        let state = Cell::new(Keyboards {
            legacy: present,
            ..keys
        });
        let mut removed = Vec::new();
        for _ in 0..2 {
            finish_switch(
                || Ok(()),
                || Ok(()),
                || {
                    retire_old_keyboards(
                        || state.get().ensure_current(true),
                        |old| {
                            let i = expected.iter().position(|s| *s == old).unwrap();
                            let mut next = state.get();
                            assert!(next.legacy[i]);
                            next.legacy[i] = false;
                            state.set(next);
                            removed.push(old);
                            Ok(())
                        },
                    )
                },
            )
            .unwrap();
        }
        assert_eq!(removed.len(), present.iter().filter(|&&v| v).count());
        assert_eq!(state.get().legacy, [false; 2]);
    }
}

#[test]
fn ignore_disabled_mismatched_and_non_chinese_profiles() {
    let mut keys = Keyboards::default();
    for (class, profile) in [(CLASS, PROFILE), LEGACY_PROFILES[0], LEGACY_PROFILES[1]] {
        let row = TF_INPUTPROCESSORPROFILE {
            dwProfileType: TF_PROFILETYPE_INPUTPROCESSOR,
            langid: LANG,
            clsid: class,
            guidProfile: profile,
            dwFlags: TF_IPP_FLAG_ENABLED,
            ..Default::default()
        };
        keys.observe(&TF_INPUTPROCESSORPROFILE { dwFlags: 0, ..row });
        keys.observe(&TF_INPUTPROCESSORPROFILE {
            langid: 0x409,
            ..row
        });
        keys.observe(&TF_INPUTPROCESSORPROFILE {
            guidProfile: GUID::zeroed(),
            ..row
        });
        keys.observe(&TF_INPUTPROCESSORPROFILE {
            dwProfileType: TF_PROFILETYPE_KEYBOARDLAYOUT,
            ..row
        });
    }
    assert_eq!(keys, Keyboards::default());
}

#[test]
fn failed_or_stale_removal_is_not_success_and_does_not_skip_the_second_profile() {
    let keys = Keyboards {
        current: true,
        legacy: [true, true],
    };
    for failure in [false, true] {
        let mut attempts = 0;
        let result = retire_old_keyboards(
            || Ok(keys),
            |_| {
                attempts += 1;
                if failure {
                    Err(E_FAIL.into())
                } else {
                    Ok(())
                }
            },
        );
        assert_eq!(attempts, 2);
        assert!(result.is_err());
    }
    assert!(retire_old_keyboards(|| keys.ensure_current(false), |_| panic!()).is_err());
    let absent = Keyboards {
        current: false,
        ..keys
    };
    assert!(retire_old_keyboards(|| absent.ensure_current(true), |_| panic!()).is_err());
    let mut reads = 0;
    let mut attempts = 0;
    let result = retire_old_keyboards(
        || {
            reads += 1;
            keys.ensure_current(reads == 1)
        },
        |_| {
            attempts += 1;
            Ok(())
        },
    );
    assert!(result.is_err());
    assert_eq!(attempts, 1);
}

#[test]
fn delayed_upgrade_resumes_only_over_the_same_enabled_legacy_default() {
    let mut keys = Keyboards {
        current: true,
        legacy: [true, true],
    };
    for (i, old) in LEGACY_PROFILES.into_iter().enumerate() {
        let arg = retry_argument(Some(old));
        assert_eq!(operation(arg), Some(Action::Resume(i)));
        assert!(keys.can_resume(i, old));
        assert!(!keys.can_resume(i, LEGACY_PROFILES[1 - i]));
        assert!(!keys.can_resume(i, (CLASS, PROFILE)));
        assert!(!keys.can_resume(i, (GUID::zeroed(), GUID::zeroed())));
        keys.legacy[i] = false;
        assert!(!keys.can_resume(i, old));
    }
    assert_eq!(retry_argument(None), "--cleanup");
    assert_eq!(retry_argument(Some((CLASS, PROFILE))), "--cleanup");
    assert_eq!(operation("--resume-2"), None);
}

#[test]
fn delayed_profile_reads_recover_or_time_out_without_repeating_writes() {
    for ready in [0, 3, 30, 31] {
        let mut attempts = 0;
        let mut pauses = 0;
        let read = wait_for(
            || {
                attempts += 1;
                (attempts > ready)
                    .then_some(())
                    .ok_or_else(|| E_FAIL.into())
            },
            || pauses += 1,
        );
        assert_eq!(read.is_ok(), ready <= 30);
        assert_eq!(pauses, ready.min(30));
        assert_eq!(attempts, pauses + 1);
    }
}

#[test]
fn late_default_confirmation_still_runs_the_verified_cleanup() {
    let result = finish_switch(|| Err(E_FAIL.into()), || Ok(()), || Ok(()));
    assert!(result.is_ok());
}

#[test]
#[ignore = "read-only probe of the current desktop"]
fn read_active_keyboard() -> Result<()> {
    unsafe {
        desktop_user()?;
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let list = profiles()?;
        println!("JuLing profiles {:?}", Keyboards::read(&list)?);
        println!("Current profile is default: {:?}", is_default(&list));
        drop(list);
        CoUninitialize();
    }
    Ok(())
}
