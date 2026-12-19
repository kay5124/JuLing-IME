#![windows_subsystem = "windows"]

mod install;
mod release;

use release::{Package, VERSION};
use std::{env, fs, process::ExitCode};
use windows::{core::*, Win32::UI::WindowsAndMessaging::*};

fn run() -> Option<()> {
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
        Some("--apply") => return install::apply(&args[1..]),
        None => {
            let available = [0, 30, 120].into_iter().find_map(|seconds| {
                std::thread::sleep(std::time::Duration::from_secs(seconds));
                release::download(false)
            })?;
            if let Some(package) = available {
                let prompt = HSTRING::from(format!(
                    "句翎注音 {} 已下載並通過驗證。\n\n現在安裝嗎？請先儲存工作並關閉使用輸入法的程式。選「否」會在下次登入時再檢查。", package.tag
                ));
                let answer = unsafe {
                    MessageBoxW(
                        None,
                        &prompt,
                        w!("句翎注音更新"),
                        MB_YESNO | MB_DEFBUTTON2 | MB_ICONINFORMATION,
                    )
                };
                if answer == IDYES && install::request(&package).is_none() {
                    unsafe {
                        MessageBoxW(None, w!("更新未完成。請重新登入再試，或從句翎注音的 GitHub 發布頁下載安裝程式。"),
                            w!("句翎注音更新"), MB_OK | MB_ICONWARNING);
                    }
                    return None;
                }
            }
        }
        _ => return None,
    }
    Some(())
}

fn main() -> ExitCode {
    if run().is_some() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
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
