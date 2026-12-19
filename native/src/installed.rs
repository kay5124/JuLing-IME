use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};
use windows::{core::*, Win32::System::Registry::*};

pub(crate) const COM_PATH: PCWSTR =
    w!("SOFTWARE\\Classes\\CLSID\\{19FDAA14-4076-4630-B428-FFE91A041AC3}\\InprocServer32");

pub fn version(text: &str) -> Option<[u32; 3]> {
    let mut parts = text.split('.');
    let mut value = [0; 3];
    for v in &mut value {
        let part = parts.next()?;
        *v = part.parse().ok()?;
        if part != v.to_string() {
            return None;
        }
    }
    parts.next().is_none().then_some(value)
}

pub fn installed() -> Option<(PathBuf, String)> {
    let mut buf = vec![0u16; 32768];
    let mut bytes = (buf.len() * 2) as u32;
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            COM_PATH,
            PCWSTR::null(),
            RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
        .ok()
        .ok()?;
    }
    let end = buf.iter().position(|&c| c == 0)?;
    let dll = PathBuf::from(OsString::from_wide(&buf[..end]));
    let name = dll.file_name()?.to_str()?;
    let ver = name.strip_prefix("JuLing64-")?.strip_suffix(".dll")?;
    version(ver)?;
    if !dll.is_absolute() || !dll.is_file() {
        return None;
    }
    Some((dll.parent()?.to_owned(), ver.to_owned()))
}

pub fn current_tool(name: &str) -> Option<PathBuf> {
    let (dir, ver) = installed()?;
    if version(&ver)? < version(env!("CARGO_PKG_VERSION"))? {
        return None;
    }
    let file = dir.join(format!("{name}-{ver}.exe"));
    file.is_file().then_some(file)
}

#[test]
fn compare_numeric_versions_only() {
    assert!(version("0.10.0") > version("0.9.1"));
    for text in ["0.5", "0.5.0.1", "+1.0.0", "0.01.0", r"0.5.0\other"] {
        assert_eq!(version(text), None);
    }
}
