//! 每個登入工作階段、每個使用者只留一份，並讓新版請舊版自己結束。
use std::time::{Duration, Instant, SystemTime};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Security::{Authorization::*, *},
        System::{Memory::*, StationsAndDesktops::*, Threading::*},
    },
};

pub type Version = [u32; 3];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Start,
    Replace,
    Exit,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Refusal {
    /// 已有一份在執行，登入啟動不必再開。
    Running,
    /// 執行中的版本比較新，舊版不得關掉它。
    Newer,
    /// 舊程序沒有在期限內結束，不強制關閉。
    Busy,
    Failed,
}

impl From<Error> for Refusal {
    fn from(_: Error) -> Self {
        Self::Failed
    }
}

pub struct Handle(pub HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// 只有本人和系統能開啟的核心物件權限。
struct Access(PSECURITY_DESCRIPTOR);

impl Access {
    fn new(sid: &str) -> Result<Self> {
        let text = HSTRING::from(format!("D:P(A;;GA;;;{sid})(A;;GA;;;SY)"));
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &text,
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )?;
        }
        Ok(Self(descriptor))
    }

    fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.0 .0,
            bInheritHandle: false.into(),
        }
    }
}

impl Drop for Access {
    fn drop(&mut self) {
        unsafe {
            LocalFree(Some(HLOCAL(self.0 .0)));
        }
    }
}

unsafe fn process_token() -> Result<Handle> {
    let mut token = HANDLE::default();
    OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
    Ok(Handle(token))
}

pub fn user_sid() -> Result<String> {
    unsafe {
        let token = process_token()?;
        // TOKEN_USER 開頭是指標，用 u64 確保對齊。
        let mut data = [0u64; 32];
        let mut size = 0;
        GetTokenInformation(
            token.0,
            TokenUser,
            Some(data.as_mut_ptr().cast()),
            size_of_val(&data) as u32,
            &mut size,
        )?;
        let user = &*data.as_ptr().cast::<TOKEN_USER>();
        let mut text = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut text)?;
        let result = text.to_string();
        LocalFree(Some(HLOCAL(text.0.cast())));
        result.map_err(|_| E_FAIL.into())
    }
}

/// 以系統管理員身分提升過；圖示若在此執行，會把權限帶給開啟的工具。
pub fn elevated() -> Result<bool> {
    unsafe {
        let token = process_token()?;
        let mut kind = TOKEN_ELEVATION_TYPE::default();
        let mut size = 0;
        GetTokenInformation(
            token.0,
            TokenElevationType,
            Some((&raw mut kind).cast()),
            size_of_val(&kind) as u32,
            &mut size,
        )?;
        Ok(kind == TokenElevationTypeFull)
    }
}

/// 只在目前登入者看得到的桌面執行；服務和借用其他管理員帳號的程序都不符合。
pub fn own_desktop() -> Result<bool> {
    const WSF_VISIBLE: u32 = 1;
    unsafe {
        let station = HANDLE(GetProcessWindowStation()?.0);
        let mut flags = USEROBJECTFLAGS::default();
        GetUserObjectInformationW(
            station,
            UOI_FLAGS,
            Some((&raw mut flags).cast()),
            size_of_val(&flags) as u32,
            None,
        )?;
        if flags.dwFlags & WSF_VISIBLE == 0 {
            return Ok(false);
        }
        let mut sid = [0u32; SECURITY_MAX_SID_SIZE as usize / 4];
        let mut size = 0;
        GetUserObjectInformationW(
            station,
            UOI_USER_SID,
            Some(sid.as_mut_ptr().cast()),
            SECURITY_MAX_SID_SIZE,
            Some(&mut size),
        )?;
        if size == 0 {
            return Ok(false);
        }
        let mut present = BOOL::default();
        CheckTokenMembership(None, PSID(sid.as_mut_ptr().cast()), &mut present)?;
        Ok(present.as_bool())
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Record {
    version: Version,
    process: u32,
    nonce: u32,
}

impl Record {
    /// 名稱只對應這一次執行；過期的要求找不到後來的程序。
    fn exit_event(&self, base: &str) -> HSTRING {
        HSTRING::from(format!("{base}.Exit.{}.{:08x}", self.process, self.nonce))
    }
}

const MAGIC: u32 = u32::from_le_bytes(*b"JLT1");
const WORDS: usize = 6;

struct View(MEMORY_MAPPED_VIEW_ADDRESS, #[allow(dead_code)] Handle);

impl View {
    unsafe fn map(mapping: Handle, access: FILE_MAP) -> Result<Self> {
        let view = MapViewOfFile(mapping.0, access, 0, 0, WORDS * 4);
        if view.Value.is_null() {
            return Err(Error::from_thread());
        }
        Ok(Self(view, mapping))
    }

    fn word(&self, index: usize) -> *mut u32 {
        assert!(index < WORDS);
        unsafe { self.0.Value.cast::<u32>().add(index) }
    }

    fn write(&self, record: Option<Record>) {
        unsafe {
            self.word(0).write_volatile(0);
            let Some(r) = record else { return };
            let [a, b, c] = r.version;
            for (i, value) in [a, b, c, r.process, r.nonce].into_iter().enumerate() {
                self.word(i + 1).write_volatile(value);
            }
            self.word(0).write_volatile(MAGIC);
        }
    }

    fn read(&self) -> Option<Record> {
        unsafe {
            let get = |i| self.word(i).read_volatile();
            (get(0) == MAGIC).then(|| Record {
                version: [get(1), get(2), get(3)],
                process: get(4),
                nonce: get(5),
            })
        }
    }
}

impl Drop for View {
    fn drop(&mut self) {
        unsafe {
            let _ = UnmapViewOfFile(self.0);
        }
    }
}

fn state_name(base: &str) -> HSTRING {
    HSTRING::from(format!("{base}.State"))
}

fn running(base: &str) -> Option<Record> {
    unsafe {
        let mapping = OpenFileMappingW(FILE_MAP_READ.0, false, &state_name(base)).ok()?;
        View::map(Handle(mapping), FILE_MAP_READ).ok()?.read()
    }
}

#[cfg(test)]
pub fn is_running(base: &str) -> bool {
    running(base).is_some()
}

pub fn running_version(base: &str) -> Option<Version> {
    running(base).map(|record| record.version)
}

/// 版本較舊的要求一律不動執行中的程序。
fn permitted(mode: Mode, mine: Version, running: Version) -> std::result::Result<(), Refusal> {
    match mode {
        Mode::Start => Err(Refusal::Running),
        _ if mine < running => Err(Refusal::Newer),
        _ => Ok(()),
    }
}

pub struct Instance {
    state: View,
    pub exit: Handle,
    // 最後才放開，確保別人接手時以上物件都已收好。
    _lock: Lock,
}

impl Drop for Instance {
    fn drop(&mut self) {
        self.state.write(None);
    }
}

struct Lock(Handle);

impl Drop for Lock {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.0 .0);
        }
    }
}

impl Instance {
    /// 取得唯一執行權。`Exit` 取得後由呼叫端直接放掉即可。
    pub fn acquire(
        base: &str,
        sid: &str,
        version: Version,
        mode: Mode,
        limit: Duration,
    ) -> std::result::Result<Self, Refusal> {
        let access = Access::new(sid)?;
        let attributes = access.attributes();
        let mutex = unsafe { CreateMutexW(Some(&attributes), false, &HSTRING::from(base))? };
        let mutex = Handle(mutex);
        let deadline = Instant::now() + limit;
        let mut asked: Option<Record> = None;
        let mut old_process = None;
        loop {
            match unsafe { WaitForSingleObject(mutex.0, 50) } {
                WAIT_OBJECT_0 | WAIT_ABANDONED => break,
                WAIT_TIMEOUT => (),
                _ => return Err(Refusal::Failed),
            }
            // 剛取得執行權的程序可能還沒登記，讀不到就稍後再看。
            if let Some(record) = running(base).filter(|r| Some(*r) != asked) {
                permitted(mode, version, record.version)?;
                // 先握住程序，再送要求，才能等到執行檔真正釋放；只等待，不終止。
                let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, record.process) };
                let event =
                    unsafe { OpenEventW(EVENT_MODIFY_STATE, false, &record.exit_event(base)) };
                if let Ok(event) = event.map(Handle) {
                    unsafe { SetEvent(event.0)? };
                    asked = Some(record);
                    old_process = process
                        .ok()
                        .map(Handle)
                        .filter(|_| record.process != std::process::id());
                }
            }
            if Instant::now() >= deadline {
                return Err(if mode == Mode::Start {
                    Refusal::Running
                } else {
                    Refusal::Busy
                });
            }
        }
        let lock = Lock(mutex);
        if let Some(process) = old_process {
            unsafe { WaitForSingleObject(process.0, 2000) };
        }
        let record = Record {
            version,
            process: std::process::id(),
            nonce: SystemTime::UNIX_EPOCH
                .elapsed()
                .map_or(0, |t| (t.as_nanos() / 100) as u32),
        };
        let exit = unsafe {
            Handle(CreateEventW(
                Some(&attributes),
                true,
                false,
                &record.exit_event(base),
            )?)
        };
        let state = unsafe {
            let mapping = CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                Some(&attributes),
                PAGE_READWRITE,
                0,
                (WORDS * 4) as u32,
                &state_name(base),
            )?;
            View::map(Handle(mapping), FILE_MAP_WRITE)?
        };
        state.write(Some(record));
        Ok(Self {
            state,
            exit,
            _lock: lock,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHORT: Duration = Duration::from_millis(300);
    const LONG: Duration = Duration::from_secs(10);

    fn name(test: &str) -> String {
        format!("Local\\JuLing.Tray.Test.{}.{test}", std::process::id())
    }

    fn take(base: &str, version: Version, mode: Mode, limit: Duration) -> Option<Refusal> {
        Instance::acquire(base, &user_sid().unwrap(), version, mode, limit).err()
    }

    /// 模擬執行中的圖示：收到要求才放手。
    fn host(base: &str, version: Version) -> std::thread::JoinHandle<()> {
        let (base, ready) = (base.to_owned(), std::sync::mpsc::channel());
        let sender = ready.0;
        let thread = std::thread::spawn(move || {
            let held = Instance::acquire(&base, &user_sid().unwrap(), version, Mode::Start, LONG);
            let held = held.ok().unwrap();
            sender.send(()).unwrap();
            assert_eq!(
                unsafe { WaitForSingleObject(held.exit.0, 20000) },
                WAIT_OBJECT_0
            );
        });
        ready.1.recv().unwrap();
        thread
    }

    #[test]
    fn older_requests_never_close_a_newer_tray() {
        let base = name("older");
        let tray = host(&base, [0, 10, 0]);
        for mode in [Mode::Replace, Mode::Exit] {
            assert_eq!(take(&base, [0, 9, 9], mode, LONG), Some(Refusal::Newer));
        }
        assert_eq!(
            take(&base, [1, 0, 0], Mode::Start, LONG),
            Some(Refusal::Running)
        );
        assert!(!tray.is_finished());
        assert_eq!(take(&base, [0, 10, 0], Mode::Exit, LONG), None);
        tray.join().unwrap();
    }

    #[test]
    fn newer_and_same_version_take_over() {
        for (test, next) in [("newer", [0, 8, 0]), ("same", [0, 7, 0])] {
            let base = name(test);
            let tray = host(&base, [0, 7, 0]);
            assert_eq!(take(&base, next, Mode::Replace, LONG), None);
            tray.join().unwrap();
            assert_eq!(running(&base), None);
        }
    }

    #[test]
    fn an_unresponsive_tray_is_left_alone() {
        let base = name("busy");
        let (sender, ready) = std::sync::mpsc::channel();
        let (release, wait) = std::sync::mpsc::channel::<()>();
        let copy = base.clone();
        let thread = std::thread::spawn(move || {
            let sid = user_sid().unwrap();
            let _held = Instance::acquire(&copy, &sid, [0, 7, 0], Mode::Start, LONG)
                .ok()
                .unwrap();
            sender.send(()).unwrap();
            let _ = wait.recv();
        });
        ready.recv().unwrap();
        let started = Instant::now();
        assert_eq!(
            take(&base, [0, 8, 0], Mode::Replace, SHORT),
            Some(Refusal::Busy)
        );
        assert!(started.elapsed() < Duration::from_secs(3));
        assert!(running(&base).is_some());
        drop(release);
        thread.join().unwrap();
    }

    #[test]
    fn a_stale_request_cannot_reach_the_next_tray() {
        let old = Record {
            version: [0, 7, 0],
            process: 7,
            nonce: 1,
        };
        let next = Record { nonce: 2, ..old };
        assert_ne!(old.exit_event("x"), next.exit_event("x"));
    }

    #[test]
    fn exit_without_a_tray_is_success() {
        assert_eq!(take(&name("none"), [0, 7, 0], Mode::Exit, SHORT), None);
    }

    #[test]
    fn other_accounts_get_no_access() {
        // 以系統帳號代替另一個帳號，確認本人以外的名稱空間打不開。
        let base = name("foreign");
        let access = Access::new("S-1-5-18").unwrap();
        let _mutex = Handle(unsafe {
            CreateMutexW(
                Some(&access.attributes()),
                false,
                &HSTRING::from(base.as_str()),
            )
            .unwrap()
        });
        assert_eq!(
            take(&base, [0, 7, 0], Mode::Replace, SHORT),
            Some(Refusal::Failed)
        );
    }
}
