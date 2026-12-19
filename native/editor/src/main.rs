//! 句翎注音的個人設定與話術庫。更新交由獨立更新程式處理。
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod diagnostics;
#[path = "../../src/installed.rs"]
mod installed;
mod library;
mod preferences;
mod settings;
mod ui;
#[path = "../../update_result.rs"]
mod update_result;

#[cfg(test)]
static WINDOW_TESTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn main() {
    use windows::{core::w, Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID};
    let mut args = std::env::args().skip(1);
    let settings = args.next().as_deref() == Some("--settings");
    let app_id = if settings {
        w!("JuLing.IME.Settings")
    } else {
        w!("JuLing.IME.Library")
    };
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(app_id);
    }
    if settings {
        let source = args.next().filter(|s| installed::version(s).is_some());
        open_settings(source);
        return;
    }
    ui::run();
}

fn open_settings(source_version: Option<String>) {
    let saved = match preferences::load() {
        Ok(value) => value,
        Err(message) => {
            use windows::{core::*, Win32::UI::WindowsAndMessaging::*};
            unsafe {
                MessageBoxW(
                    None,
                    &HSTRING::from(message),
                    w!("句翎設定"),
                    MB_ICONWARNING | MB_OK,
                );
            }
            return;
        }
    };
    settings::run(settings_model(saved, source_version));
}

fn settings_model(
    saved: preferences::Preferences,
    source_version: Option<String>,
) -> settings::Model {
    settings::Model {
        reload: preferences::load,
        simplified: saved.simplified,
        auto_select: saved.auto_select,
        full_width: saved.full_width,
        version: env!("CARGO_PKG_VERSION").to_owned(),
        source_version,
        save_simplified: preferences::simplified,
        save_auto_select: preferences::auto_select,
        save_full_width: preferences::full_width,
        open_library: preferences::open_library,
        diagnose: diagnostics::diagnose,
        check_update: preferences::check_update,
    }
}
