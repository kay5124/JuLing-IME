use crate::release::{decode, hex, newer, Package, MAX, VERSION};
use aws_lc_rs::rand::{SecureRandom, SystemRandom};
use std::{
    env,
    fs::{self, OpenOptions},
    io::{Read, Write},
    os::windows::fs::OpenOptionsExt,
    process::Command,
    ptr,
};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::*,
        Security::{Authorization::*, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES},
        Storage::FileSystem::{MoveFileExW, MOVEFILE_DELAY_UNTIL_REBOOT},
        System::{
            Memory::*,
            Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE},
        },
        UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL},
    },
};

struct Owned(HANDLE);
impl Drop for Owned {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn nonce() -> Option<String> {
    let mut bytes = [0; 16];
    SystemRandom::new().fill(&mut bytes).ok()?;
    Some(hex(&bytes))
}

fn mapping_name(id: &str) -> HSTRING {
    HSTRING::from(format!("Local\\JuLing-{id}"))
}

fn share(id: &str, data: &[u8]) -> Option<Owned> {
    let size = u32::try_from(data.len()).ok()?;
    unsafe {
        let mut acl = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            w!("D:P(A;;GA;;;OW)(A;;GR;;;BA)(A;;GR;;;SY)"),
            SDDL_REVISION_1,
            &mut acl,
            None,
        )
        .ok()?;
        let attrs = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: acl.0,
            ..Default::default()
        };
        let name = mapping_name(id);
        let result = CreateFileMappingW(
            INVALID_HANDLE_VALUE,
            Some(&attrs),
            PAGE_READWRITE,
            0,
            size,
            &name,
        );
        let existed = GetLastError() == ERROR_ALREADY_EXISTS;
        LocalFree(Some(HLOCAL(acl.0)));
        let file = Owned(result.ok()?);
        if existed {
            return None;
        }
        let view = MapViewOfFile(file.0, FILE_MAP_WRITE, 0, 0, data.len());
        if view.Value.is_null() {
            return None;
        }
        ptr::copy_nonoverlapping(data.as_ptr(), view.Value.cast(), data.len());
        UnmapViewOfFile(view).ok()?;
        Some(file)
    }
}

fn receive(id: &str, size: usize) -> Option<Vec<u8>> {
    decode(id, 16)?;
    if !(2..=MAX).contains(&size) {
        return None;
    }
    unsafe {
        let file = Owned(OpenFileMappingW(FILE_MAP_READ.0, false, &mapping_name(id)).ok()?);
        let view = MapViewOfFile(file.0, FILE_MAP_READ, 0, 0, size);
        if view.Value.is_null() {
            return None;
        }
        let mut data = vec![0; size];
        ptr::copy_nonoverlapping(view.Value.cast(), data.as_mut_ptr(), size);
        UnmapViewOfFile(view).ok()?;
        Some(data)
    }
}

pub fn request(package: &Package) -> Option<bool> {
    let id = nonce()?;
    let _mapping = share(&id, &package.data)?;
    let exe = HSTRING::from(env::current_exe().ok()?.as_os_str());
    let arguments = HSTRING::from(format!(
        "--apply {id} {} {} {}",
        package.data.len(),
        package.tag,
        hex(&package.signature)
    ));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(arguments.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe {
        if let Err(error) = ShellExecuteExW(&mut info) {
            return (error.code() == ERROR_CANCELLED.to_hresult()).then_some(false);
        }
        if info.hProcess.is_invalid() {
            return None;
        }
        let process = Owned(info.hProcess);
        if WaitForSingleObject(process.0, INFINITE) != WAIT_OBJECT_0 {
            return None;
        }
        let mut code = 0;
        GetExitCodeProcess(process.0, &mut code).ok()?;
        (code == 0).then_some(true)
    }
}

pub fn apply(args: &[String]) -> Option<()> {
    let [id, length, tag, sig] = args else {
        return None;
    };
    if !newer(tag, VERSION) {
        return None;
    }
    let data = receive(id, length.parse().ok()?)?;
    let package = Package::verify(tag.clone(), data, decode(sig, 64)?)?;
    launch(&package)
}

fn launch(package: &Package) -> Option<()> {
    let exe = env::current_exe().ok()?;
    let dir = exe.parent()?;
    let path = dir.join(format!("JuLing-Setup-{}.exe", nonce()?));
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .share_mode(0)
        .open(&path)
        .ok()?;
    let written = output
        .write_all(&package.data)
        .and_then(|_| output.sync_all());
    drop(output);
    let result = (|| {
        written.ok()?;
        let mut locked = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&path)
            .ok()?;
        let mut bytes = Vec::new();
        (&mut locked)
            .take(MAX as u64 + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes != package.data {
            return None;
        }
        let status = Command::new(&path).current_dir(dir).status().ok()?;
        status.success().then_some(())
    })();
    if fs::remove_file(&path).is_err() {
        unsafe {
            let _ = MoveFileExW(
                &HSTRING::from(path.as_os_str()),
                PCWSTR::null(),
                MOVEFILE_DELAY_UNTIL_REBOOT,
            );
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transfer_is_bounded_and_lives_only_while_held() {
        let id = nonce().unwrap();
        let mapping = share(&id, b"example").unwrap();
        assert_eq!(receive(&id, 7).unwrap(), b"example");
        assert!(receive(&id, MAX + 1).is_none());
        assert!(receive("../setup", 7).is_none());
        assert!(apply(&[id.clone(), "7".into(), "v99.0.0".into(), "00".repeat(64)]).is_none());
        drop(mapping);
        assert!(receive(&id, 7).is_none());
    }
}
