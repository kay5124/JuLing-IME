use crate::installed::version;
use std::{collections::BTreeSet, mem::size_of};
use windows::Win32::{
    Foundation::{CloseHandle, ERROR_BAD_LENGTH, HANDLE},
    System::{
        Diagnostics::ToolHelp::*, RemoteDesktop::ProcessIdToSessionId,
        Threading::GetCurrentProcessId,
    },
};

struct Snapshot(HANDLE);

impl Drop for Snapshot {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn snapshot(flags: CREATE_TOOLHELP_SNAPSHOT_FLAGS, pid: u32) -> Option<Snapshot> {
    for _ in 0..3 {
        match unsafe { CreateToolhelp32Snapshot(flags, pid) } {
            Ok(handle) => return Some(Snapshot(handle)),
            Err(e) if e.code() == ERROR_BAD_LENGTH.to_hresult() => continue,
            Err(_) => break,
        }
    }
    None
}

fn session(pid: u32) -> Option<u32> {
    let mut id = 0;
    unsafe { ProcessIdToSessionId(pid, &mut id) }.ok()?;
    Some(id)
}

fn label(buf: &[u16]) -> String {
    let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

fn module_version(name: &str) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    let (kind, file) = lower.strip_suffix(".dll")?.split_once('-')?;
    if !matches!(kind, "juling32" | "juling64" | "wheat32" | "wheat64") {
        return None;
    }
    version(file)?;
    Some(file.to_owned())
}

fn only_old(versions: impl Iterator<Item = String>, current: &str) -> Option<String> {
    let newest = versions.max_by_key(|v| version(v))?;
    (version(&newest)? < version(current)?).then_some(newest)
}

fn loaded(pid: u32, current: &str) -> Option<String> {
    let modules = snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid)?;
    let mut module = MODULEENTRY32W {
        dwSize: size_of::<MODULEENTRY32W>() as u32,
        ..Default::default()
    };
    unsafe { Module32FirstW(modules.0, &mut module) }.ok()?;
    let mut versions = Vec::new();
    loop {
        let first = u8::try_from(module.szModule[0]).unwrap_or_default();
        if matches!(first.to_ascii_lowercase(), b'j' | b'w') {
            if let Some(v) = module_version(&label(&module.szModule)) {
                versions.push(v);
            }
        }
        if unsafe { Module32NextW(modules.0, &mut module) }.is_err() {
            return only_old(versions.into_iter(), current);
        }
    }
}

pub fn diagnose() -> Result<String, String> {
    let current = crate::installed::installed()
        .map(|(_, ver)| ver)
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned());
    let id =
        session(unsafe { GetCurrentProcessId() }).ok_or("無法判斷目前的 Windows 工作階段。")?;
    let processes = snapshot(TH32CS_SNAPPROCESS, 0).ok_or("無法讀取程式清單，請再試一次。")?;
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    unsafe { Process32FirstW(processes.0, &mut entry) }.map_err(|_| "無法讀取程式清單。")?;
    let mut apps = BTreeSet::new();
    loop {
        let pid = entry.th32ProcessID;
        if session(pid) == Some(id) {
            if let Some(v) = loaded(pid, &current) {
                let exe = label(&entry.szExeFile);
                let name = match exe.to_ascii_lowercase().as_str() {
                    "explorer.exe" => "檔案總管",
                    "applicationframehost.exe" => "Windows 應用程式框架",
                    "systemsettings.exe" => "Windows 設定",
                    _ => exe.strip_suffix(".exe").unwrap_or(&exe),
                };
                apps.insert(format!("{name}　v{v}"));
            }
        }
        if unsafe { Process32NextW(processes.0, &mut entry) }.is_err() {
            break;
        }
    }
    if apps.is_empty() {
        return Ok("可檢查的程式中，沒有發現只載入舊版句翎的程式。".into());
    }
    let mut lines: Vec<_> = apps.into_iter().collect();
    lines.push(
        "以上是載入的元件版本。若右鍵選單已可用且引擎是新版，無須重開。否則請從開始功能表開啟「切換新版句翎」。".into(),
    );
    Ok(lines.join("\n"))
}

#[test]
fn recognize_only_older_ime_modules() {
    let old_version =
        |name: &str, current: &str| only_old(module_version(name).into_iter(), current);
    for versions in [["0.4.1", "0.6.2"], ["0.6.2", "0.4.1"], ["0.6.1", "0.10.0"]] {
        assert_eq!(
            only_old(versions.into_iter().map(String::from), "0.6.2"),
            None
        );
    }
    for name in [
        "Wheat64-0.2.0.dll",
        "JuLing32-0.4.1.dll",
        "JULING64-0.4.0.DLL",
    ] {
        assert!(old_version(name, "0.5.0").is_some());
    }
    for name in [
        "other-0.1.0.dll",
        "JuLing64-0.5.0.dll",
        "JuLing64-0.10.0.dll",
        "JuLing32-bad.dll",
    ] {
        assert!(old_version(name, "0.5.0").is_none());
    }
}

#[test]
#[ignore = "local read-only check on a Windows desktop"]
fn installed_session() {
    println!("{}", diagnose().unwrap());
}
