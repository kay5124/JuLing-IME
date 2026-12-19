//! 句翎工作列圖示：切換全域偏好，並提供設定、話術庫、更新和重新啟用的捷徑。
#![cfg_attr(not(test), windows_subsystem = "windows")]

#[path = "juling-tray/icon.rs"]
mod icon;
#[allow(dead_code)]
#[path = "../installed.rs"]
mod installed;
#[path = "juling-tray/instance.rs"]
mod instance;
#[path = "juling-tray/preferences.rs"]
mod preferences;
#[path = "juling-tray/tools.rs"]
mod tools;
#[path = "juling-tray/width_watch.rs"]
mod width_watch;

use instance::{Instance, Mode, Refusal, Version};
use std::{
    path::{Path, PathBuf},
    process::ExitCode,
    time::Duration,
};
use windows::Win32::UI::HiDpi::*;

const FAILED: u8 = 1;
const NEWER: u8 = 2;
const BUSY: u8 = 3;

fn mode(args: &[String]) -> Option<Mode> {
    match args {
        [] => Some(Mode::Start),
        [only] if only == "--replace" => Some(Mode::Replace),
        [only] if only == "--exit" => Some(Mode::Exit),
        _ => None,
    }
}

fn limit(mode: Mode) -> Duration {
    match mode {
        Mode::Start => Duration::from_secs(1),
        Mode::Replace => Duration::from_secs(30),
        Mode::Exit => Duration::from_secs(10),
    }
}

fn host(
    base: &str,
    sid: &str,
    version: Version,
    mode: Mode,
    notify: icon::Notify,
    dir: &Path,
    settings: Option<PathBuf>,
) -> u8 {
    match Instance::acquire(base, sid, version, mode, limit(mode)) {
        Ok(_) if mode == Mode::Exit => 0,
        Ok(instance) => icon::run(notify, dir, settings, &instance.exit).map_or(FAILED, |_| 0),
        Err(Refusal::Running) => 0,
        Err(Refusal::Newer) => NEWER,
        Err(Refusal::Busy) => BUSY,
        Err(Refusal::Failed) => FAILED,
    }
}

fn run() -> Option<u8> {
    let args: Vec<_> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let mode = mode(&args)?;
    if !instance::own_desktop().ok()? {
        return None;
    }
    let version = installed::version(env!("CARGO_PKG_VERSION"))?;
    let file = std::env::current_exe().ok()?;
    let dir = file.parent()?;
    if mode != Mode::Exit {
        // 先確認自己能接手，才去動執行中的那一份。
        if instance::elevated().ok()? || !tools::complete(dir) {
            return None;
        }
        let current = installed::installed().and_then(|(_, text)| installed::version(&text));
        if current.is_some_and(|current| current > version) {
            return Some(NEWER);
        }
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
    }
    let sid = instance::user_sid().ok()?;
    let base = format!("Local\\JuLing.Tray.{sid}");
    if mode == Mode::Start && instance::running_version(&base).is_some_and(|v| v >= version) {
        return Some(0);
    }
    let settings = juling_engine::library::user_dir();
    Some(host(&base, &sid, version, mode, icon::shell, dir, settings))
}

fn main() -> ExitCode {
    ExitCode::from(run().unwrap_or(FAILED))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Child, Command, Stdio};
    use std::time::Instant;

    #[test]
    fn only_exact_arguments() {
        let parse = |args: &[&str]| mode(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(parse(&[]), Some(Mode::Start));
        assert_eq!(parse(&["--replace"]), Some(Mode::Replace));
        assert_eq!(parse(&["--exit"]), Some(Mode::Exit));
        for args in [
            &["--settings"][..],
            &[""],
            &["--exit", "x"],
            &["--replace", "--exit"],
        ] {
            assert_eq!(parse(args), None);
        }
    }

    const BASE: &str = "JULING_TRAY_TEST_BASE";

    #[test]
    #[ignore = "installer/build.ps1 generates the actual tray icons before running this"]
    fn packaged_width_icons_follow_the_engine() {
        use std::sync::{mpsc, OnceLock};
        use windows::Win32::{
            Foundation::HANDLE,
            System::Threading::{CreateEventW, SetEvent},
            UI::{
                Shell::{NIF_ICON, NIM_ADD, NIM_MODIFY},
                WindowsAndMessaging::{LoadIconW, IDI_APPLICATION},
            },
        };

        static TIPS: OnceLock<mpsc::Sender<String>> = OnceLock::new();
        let (tx, rx) = mpsc::channel();
        TIPS.set(tx).unwrap();
        let notify: icon::Notify = |op, data| {
            if data.uID == 2
                && matches!(op, NIM_ADD | NIM_MODIFY)
                && data.uFlags.contains(NIF_ICON)
                && !data.hIcon.is_invalid()
                && Some(data.hIcon) != unsafe { LoadIconW(None, IDI_APPLICATION) }.ok()
            {
                let tip = String::from_utf16_lossy(&data.szTip);
                let _ = TIPS.get().unwrap().send(tip);
            }
            true
        };
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
        let folder = preferences::tests::Folder::new("packaged-icons");
        let dir = folder.0.clone();
        let exit = instance::Handle(unsafe { CreateEventW(None, true, false, None).unwrap() });
        let event = exit.0 .0 as isize;
        let driver = std::thread::spawn(move || {
            let expect = |width: &str| {
                rx.recv_timeout(Duration::from_secs(5))
                    .is_ok_and(|tip| tip.contains(width))
            };
            let mut engine = juling_engine::Engine::new(dir.clone());
            let half = expect("半形");
            engine.toggle_width();
            let full = half && expect("全形");
            let saved = preferences::Preference::FullWidth.save(&dir, false);
            let restored = full && expect("半形");
            unsafe { SetEvent(HANDLE(event as _)).unwrap() };
            (half, full, saved.is_ok(), restored)
        });
        let result = icon::run(notify, &assets, Some(folder.0.clone()), &exit);
        let states = driver.join().unwrap();
        result.unwrap();
        assert_eq!(states, (true, true, true, true));
    }

    struct Tray(Child);

    impl Tray {
        fn start(base: &str, version: &str, mode: &str) -> Self {
            let child = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "tests::isolated_process", "--ignored"])
                .env(BASE, base)
                .env("JULING_TRAY_TEST_VERSION", version)
                .env("JULING_TRAY_TEST_MODE", mode)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap();
            Self(child)
        }

        fn code(&mut self) -> i32 {
            let deadline = Instant::now() + Duration::from_secs(40);
            loop {
                if let Some(status) = self.0.try_wait().unwrap() {
                    return status.code().unwrap();
                }
                assert!(Instant::now() < deadline, "process did not finish");
                std::thread::sleep(Duration::from_millis(20));
            }
        }

        fn alive(&mut self) -> bool {
            self.0.try_wait().unwrap().is_none()
        }
    }

    impl Drop for Tray {
        fn drop(&mut self) {
            // 測試失敗時只收自己開的程序。
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[test]
    #[ignore = "started by processes_hand_over"]
    fn isolated_process() {
        let Ok(base) = std::env::var(BASE) else {
            return;
        };
        let version =
            installed::version(&std::env::var("JULING_TRAY_TEST_VERSION").unwrap()).unwrap();
        let args: Vec<_> = std::env::var("JULING_TRAY_TEST_MODE")
            .into_iter()
            .filter(|mode| !mode.is_empty())
            .collect();
        let sid = instance::user_sid().unwrap();
        let code = host(
            &base,
            &sid,
            version,
            mode(&args).unwrap(),
            |_, _| true,
            Path::new(r"C:\juling-tray-missing"),
            None,
        );
        std::process::exit(code.into());
    }

    #[test]
    fn processes_hand_over() {
        let base = format!("Local\\JuLing.Tray.Test.{}.process", std::process::id());
        let start = |version, mode| Tray::start(&base, version, mode);

        let mut first = start("0.7.0", "--replace");
        assert_eq!(wait_then_start(&base, &mut first), 0);
        // 新版接手，舊版正常結束。
        let mut second = start("0.10.0", "--replace");
        assert_eq!(first.code(), 0);
        // 舊版不能關掉新版，登入啟動也不會多開一份。
        assert_eq!(wait_then_start(&base, &mut second), 0);
        assert_eq!(start("0.9.0", "--replace").code(), i32::from(NEWER));
        assert_eq!(start("0.9.0", "--exit").code(), i32::from(NEWER));
        assert!(second.alive());
        // 同時要求交接，最後只留一份。
        let mut burst: Vec<_> = (0..4).map(|_| start("0.10.0", "--replace")).collect();
        assert_eq!(second.code(), 0);
        let deadline = Instant::now() + Duration::from_secs(40);
        while burst
            .iter_mut()
            .filter_map(|tray| tray.alive().then_some(()))
            .count()
            > 1
        {
            assert!(Instant::now() < deadline, "more than one tray remains");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(start("0.10.0", "--exit").code(), 0);
        assert!(burst.iter_mut().all(|tray| tray.code() == 0));
        assert_eq!(start("0.10.0", "--exit").code(), 0);
    }

    /// 等圖示程序就緒後，再開一次登入啟動；後者應直接結束。
    fn wait_then_start(base: &str, tray: &mut Tray) -> i32 {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !instance::is_running(base) {
            assert!(Instant::now() < deadline, "tray did not start");
            std::thread::sleep(Duration::from_millis(20));
        }
        let code = Tray::start(base, "0.11.0", "").code();
        assert!(tray.alive());
        code
    }
}
