use super::*;
use std::{mem::size_of_val, path::Path};
use windows::Win32::System::Memory::*;

const SIZE: usize = size_of::<Packet>() + MAX_TEXT;

pub struct Handle(pub HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

pub struct Channel {
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    pub request: Handle,
    pub reply: Handle,
    pub stop: Handle,
}

impl Drop for Channel {
    fn drop(&mut self) {
        unsafe {
            let _ = UnmapViewOfFile(self.view);
        }
    }
}

impl Channel {
    pub fn map([mapping, request, reply, stop]: [Handle; 4]) -> Result<Self> {
        let view = unsafe { MapViewOfFile(mapping.0, FILE_MAP_ALL_ACCESS, 0, 0, SIZE) };
        if view.Value.is_null() {
            return Err(Error::from_thread());
        }
        Ok(Self {
            view,
            request,
            reply,
            stop,
        })
    }

    // 同一時間只有取得事件的一端讀寫。逾時後整個通道作廢，不重用記憶體。
    pub fn send(&self, packet: &Packet, text: &[u8], event: HANDLE) -> Result<()> {
        if text.len() > MAX_TEXT || packet.length as usize != text.len() {
            return Err(E_INVALIDARG.into());
        }
        unsafe {
            let ptr = self.view.Value.cast::<Packet>();
            ptr.write(*packet);
            std::ptr::copy_nonoverlapping(text.as_ptr(), ptr.add(1).cast(), text.len());
            SetEvent(event)
        }
    }

    pub fn receive(&self, seq: u32) -> Result<Packet> {
        let p = unsafe { self.view.Value.cast::<Packet>().read() };
        if p.protocol != PROTOCOL || p.seq != seq || p.length as usize > MAX_TEXT {
            return Err(E_FAIL.into());
        }
        Ok(p)
    }

    pub fn take_text(&self, p: &Packet) -> Result<Option<String>> {
        if p.length == 0 {
            return Ok(None);
        }
        let mut data = vec![0u8; p.length as usize];
        unsafe {
            let start = self.view.Value.cast::<u8>().add(size_of::<Packet>());
            std::ptr::copy_nonoverlapping(start, data.as_mut_ptr(), data.len());
            start.write_bytes(0, data.len());
        }
        if data.contains(&0) {
            return Err(E_FAIL.into());
        }
        String::from_utf8(data).map(Some).map_err(|_| E_FAIL.into())
    }
}

fn inherit(handle: HANDLE, access: u32) -> Result<Handle> {
    unsafe {
        let mut copy = HANDLE::default();
        let this = GetCurrentProcess();
        let options = if access == 0 {
            DUPLICATE_SAME_ACCESS
        } else {
            DUPLICATE_HANDLE_OPTIONS(0)
        };
        DuplicateHandle(this, handle, this, &mut copy, access, true, options)?;
        Ok(Handle(copy))
    }
}

struct Attributes(LPPROC_THREAD_ATTRIBUTE_LIST);
impl Drop for Attributes {
    fn drop(&mut self) {
        unsafe {
            DeleteProcThreadAttributeList(self.0);
        }
    }
}

#[cfg(test)]
pub fn desktop_name() -> HSTRING {
    HSTRING::from(format!("JuLingEngineTest-{}", std::process::id()))
}

pub fn spawn(exe: &Path) -> Result<(Channel, Handle)> {
    let dir = exe
        .parent()
        .filter(|p| p.is_absolute())
        .ok_or(E_INVALIDARG)?;
    unsafe {
        let event = || CreateEventW(None, false, false, None).map(Handle);
        let mapping = Handle(CreateFileMappingW(
            INVALID_HANDLE_VALUE,
            None,
            PAGE_READWRITE,
            0,
            SIZE as u32,
            None,
        )?);
        let local = [mapping, event()?, event()?, event()?];
        let handles = [
            inherit(local[0].0, 0)?,
            inherit(local[1].0, 0)?,
            inherit(local[2].0, 0)?,
            inherit(local[3].0, 0)?,
            inherit(GetCurrentProcess(), PROCESS_SYNCHRONIZE.0)?,
        ];
        let channel = Channel::map(local)?;
        let raw = handles.each_ref().map(|h| h.0);
        let mut bytes = 0;
        let _ = InitializeProcThreadAttributeList(None, 1, None, &mut bytes);
        if bytes == 0 {
            return Err(E_FAIL.into());
        }
        let mut storage = vec![0usize; bytes.div_ceil(size_of::<usize>())];
        let list = LPPROC_THREAD_ATTRIBUTE_LIST(storage.as_mut_ptr().cast());
        InitializeProcThreadAttributeList(Some(list), 1, None, &mut bytes)?;
        let _attrs = Attributes(list);
        UpdateProcThreadAttribute(
            list,
            0,
            PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
            Some(raw.as_ptr().cast()),
            size_of_val(&raw),
            None,
            None,
        )?;
        #[cfg(test)]
        let desktop = desktop_name();
        let startup = STARTUPINFOEXW {
            StartupInfo: STARTUPINFOW {
                cb: size_of::<STARTUPINFOEXW>() as u32,
                #[cfg(test)]
                lpDesktop: PWSTR(desktop.as_ptr().cast_mut()),
                ..Default::default()
            },
            lpAttributeList: list,
        };
        let mut info = PROCESS_INFORMATION::default();
        let mut args = String::from("JuLingEngine --session-v1");
        for h in raw {
            args.push_str(&format!(" {}", h.0 as usize));
        }
        let mut args: Vec<u16> = args.encode_utf16().chain([0]).collect();
        CreateProcessW(
            &HSTRING::from(exe.as_os_str()),
            Some(PWSTR(args.as_mut_ptr())),
            None,
            None,
            true,
            EXTENDED_STARTUPINFO_PRESENT | CREATE_NO_WINDOW,
            None,
            &HSTRING::from(dir.as_os_str()),
            &startup.StartupInfo,
            &mut info,
        )?;
        drop(handles);
        let _ = CloseHandle(info.hThread);
        Ok((channel, Handle(info.hProcess)))
    }
}
