#![windows_subsystem = "windows"]

mod install;
mod release;
#[path = "../../update_result.rs"]
mod update_result;

use release::{Package, VERSION};
use std::{env, fs, process::ExitCode};
use windows::{core::*, Win32::UI::WindowsAndMessaging::*};

fn check(manual: bool) -> u8 {
    let attempts: &[u64] = if manual { &[0] } else { &[0, 30, 120] };
    let result = attempts.iter().find_map(|&seconds| {
        std::thread::sleep(std::time::Duration::from_secs(seconds));
        release::download(false)
    });
    let package = match result {
        Some(Some(package)) => package,
        Some(None) => return update_result::CURRENT,
        None => return update_result::FAILED,
    };
    let prompt = HSTRING::from(format!(
        "句翎注音 {} 已下載並通過驗證。\n\n現在安裝嗎？若選「否」，下次登入會再檢查。",
        package.tag
    ));
    let answer = unsafe {
        MessageBoxW(
            None,
            &prompt,
            w!("句翎注音更新"),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONINFORMATION,
        )
    };
    if answer != IDYES {
        return update_result::DEFERRED;
    }
    match install::request(&package) {
        Some(true) => update_result::INSTALLED,
        Some(false) => update_result::DEFERRED,
        None => {
            if !manual {
                notify(update_result::FAILED);
            }
            update_result::FAILED
        }
    }
}

fn notify(code: u8) {
    let (text, icon) = match update_result::message(code) {
        Ok(message) => (message, MB_ICONINFORMATION),
        Err(message) => (message, MB_ICONWARNING),
    };
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), w!("句翎注音更新"), MB_OK | icon);
    }
}

fn run() -> Option<u8> {
    let args: Vec<_> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--verify-local") if args.len() == 2 => {
            let path = &args[1];
            let data = fs::read(path).ok()?;
            let signature = fs::read(format!("{path}.sig")).ok()?;
            Package::verify(format!("v{VERSION}"), data, signature)?;
        }
        Some("--verify-release") if args.len() == 1 => {
            let package = release::download(true)??;
            if package.tag != format!("v{VERSION}") {
                return None;
            }
        }
        Some("--apply") => install::apply(&args[1..])?,
        Some("--manual" | "--interactive") if args.len() == 1 => {
            let code = check(true);
            if args[0] == "--interactive" && code != update_result::DEFERRED {
                notify(code);
            }
            return Some(code);
        }
        None => return Some(check(false)),
        _ => return None,
    }
    Some(0)
}

fn main() -> ExitCode {
    ExitCode::from(run().unwrap_or(update_result::FAILED))
}

#[test]
fn only_newer_stable_versions() {
    use release::newer;
    assert!(newer("v1.10.0", "1.9.9"));
    for tag in [
        "v1.9.9",
        "v1.9.8",
        "v2.0.0-rc",
        "v2.0.0/..",
        "v02.0.0",
        "v2.0",
        "2.0.0",
    ] {
        assert!(!newer(tag, "1.9.9"));
    }
}
