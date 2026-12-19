#![windows_subsystem = "windows"]

#[cfg(not(test))]
#[path = "../installed.rs"]
mod installed;
#[cfg(not(test))]
#[allow(dead_code)]
#[path = "juling-tray/instance.rs"]
mod instance;

#[cfg(not(test))]
fn restore_tray() -> Option<()> {
    let (dir, build) = installed::installed()?;
    if build != env!("CARGO_PKG_VERSION")
        || std::env::current_exe().ok()? != dir.join(format!("JuLingEngine-{build}.exe"))
        || instance::elevated().ok()?
        || !instance::own_desktop().ok()?
    {
        return None;
    }
    let sid = instance::user_sid().ok()?;
    let running = instance::running_version(&format!("Local\\JuLing.Tray.{sid}"));
    let mut command = std::process::Command::new(installed::current_tool("JuLingTray")?);
    if let Some(version) = running {
        if version >= installed::version(&build)? {
            return None;
        }
        command.arg("--replace");
    }
    command.current_dir(dir).spawn().ok()?;
    Some(())
}

fn main() -> std::process::ExitCode {
    #[cfg(not(test))]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--session-v1")) {
        let _ = restore_tray();
    }
    if juling_tip::serve(env!("CARGO_PKG_VERSION")).is_ok() {
        std::process::ExitCode::SUCCESS
    } else {
        std::process::ExitCode::FAILURE
    }
}
