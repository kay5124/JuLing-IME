use crate::{installed, update_result};
use juling_engine as engine;
use std::{path::PathBuf, process::Command};

pub struct Preferences {
    pub simplified: bool,
    pub auto_select: bool,
    pub full_width: bool,
}

fn directory() -> Result<PathBuf, String> {
    engine::library::user_dir().ok_or_else(|| "找不到個人設定資料夾。".into())
}

pub fn load() -> Result<Preferences, String> {
    let dir = directory()?;
    Ok(Preferences {
        simplified: engine::read_mode(&dir).map_err(|_| "無法讀取簡繁設定。")?,
        auto_select: engine::read_auto_select(&dir).map_err(|_| "無法讀取選字設定。")?,
        full_width: engine::read_full_width(&dir).map_err(|_| "無法讀取標點設定。")?,
    })
}

pub fn simplified(value: bool) -> Result<(), String> {
    engine::save_mode(&directory()?, value).map_err(|_| "無法儲存簡繁設定。".into())
}

pub fn auto_select(value: bool) -> Result<(), String> {
    engine::save_auto_select(&directory()?, value).map_err(|_| "無法儲存選字設定。".into())
}

pub fn full_width(value: bool) -> Result<(), String> {
    engine::save_full_width(&directory()?, value).map_err(|_| "無法儲存標點設定。".into())
}

pub fn open_library() -> Result<(), String> {
    let exe = installed::current_tool("JuLingEditor")
        .or_else(|| std::env::current_exe().ok())
        .ok_or("找不到話術庫。")?;
    Command::new(exe)
        .spawn()
        .map(|_| ())
        .map_err(|_| "無法開啟話術庫。".into())
}

pub fn check_update() -> Result<String, String> {
    let exe = installed::current_tool("JuLingUpdate")
        .or_else(|| {
            let name = concat!("JuLingUpdate-", env!("CARGO_PKG_VERSION"), ".exe");
            std::env::current_exe()
                .ok()
                .map(|exe| exe.with_file_name(name))
        })
        .ok_or("找不到更新程式。")?;
    let status = Command::new(exe)
        .arg("--manual")
        .status()
        .map_err(|_| "無法開啟更新程式，請重新安裝句翎注音。")?;
    let code = status.code().and_then(|n| u8::try_from(n).ok());
    update_result::message(code.unwrap_or(update_result::FAILED))
}

#[test]
fn update_status_is_explicit() {
    assert!(update_result::message(0).unwrap().contains("最新"));
    assert!(update_result::message(1).is_err());
    assert!(update_result::message(2).unwrap().contains("未安裝"));
    assert!(update_result::message(3).unwrap().contains("已完成"));
    assert!(update_result::message(99).is_err());
}

#[test]
fn settings_reach_a_running_engine_without_resetting_other_choices() {
    use std::{env, fs};
    let dir = env::temp_dir().join(format!("juling-settings-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let mut running = engine::Engine::new(dir.join("PIME").join("Wheat"));
    let status = Command::new(env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            "preferences::save_in_temporary_profile",
        ])
        .env("APPDATA", &dir)
        .env("JULING_ISOLATED_SETTINGS", &dir)
        .status()
        .unwrap();
    running.refresh_mode();
    fs::remove_dir_all(&dir).unwrap();
    assert!(status.success());
    assert!(running.simplified() && running.full_width() && !running.auto_select());
}

#[test]
#[ignore = "called in a separate process with isolated APPDATA"]
fn save_in_temporary_profile() {
    let dir = std::env::var_os("JULING_ISOLATED_SETTINGS").unwrap();
    assert_eq!(std::env::var_os("APPDATA"), Some(dir));
    let defaults = load().unwrap();
    assert!(!defaults.simplified && !defaults.full_width && defaults.auto_select);
    simplified(true).unwrap();
    auto_select(false).unwrap();
    full_width(true).unwrap();
    let prefs = load().unwrap();
    assert!(prefs.simplified && prefs.full_width && !prefs.auto_select);
}
