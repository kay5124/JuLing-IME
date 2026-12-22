//! 跟著設定資料夾的檔案替換更新，不必讓每個輸入法程序通知工作列。
use std::path::Path;
use windows::{
    core::HSTRING,
    Win32::{
        Foundation::{HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
        Storage::FileSystem::{
            FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
            FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
        },
        System::Threading::{WaitForMultipleObjects, WaitForSingleObject, INFINITE},
    },
};

struct Changes(HANDLE);

impl Drop for Changes {
    fn drop(&mut self) {
        unsafe {
            let _ = FindCloseChangeNotification(self.0);
        }
    }
}

/// 共用原本等待退出的執行緒。通知本身不帶資料，由視窗讀回目前設定。
pub(super) fn watch(dir: Option<&Path>, exit: HANDLE, mut refresh: impl FnMut()) {
    let Some(dir) = dir else {
        unsafe { WaitForSingleObject(exit, INFINITE) };
        return;
    };
    let path = HSTRING::from(dir);
    let flags = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE;
    loop {
        let changes = unsafe { FindFirstChangeNotificationW(&path, false, flags) }.map(Changes);
        // 先掛上監聽再讀一次，涵蓋初次顯示到開始監聽之間的變更。
        refresh();
        if let Ok(changes) = changes {
            loop {
                let result = unsafe { WaitForMultipleObjects(&[exit, changes.0], false, INFINITE) };
                if result.0 != WAIT_OBJECT_0.0 + 1 {
                    return;
                }
                if unsafe { FindNextChangeNotification(changes.0) }.is_err() {
                    break;
                }
                refresh();
            }
        }
        // 首次使用可能尚無個人資料夾，或儲存位置暫時無法監聽。
        if unsafe { WaitForSingleObject(exit, 1000) } != WAIT_TIMEOUT {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{instance::Handle, preferences::tests::Folder};
    use juling_engine::{read_full_width, save_full_width};
    use std::{sync::mpsc, thread, time::Duration};
    use windows::Win32::System::Threading::{CreateEventW, SetEvent};

    #[test]
    fn observes_first_save_replacements_and_reset_until_exit() {
        let folder = Folder::new("width-watch");
        let dir = folder.0.join("new-account");
        let exit = Handle(unsafe { CreateEventW(None, true, false, None).unwrap() });
        let event = exit.0 .0 as isize;
        let (tx, rx) = mpsc::channel();
        let path = dir.clone();
        let watcher = thread::spawn(move || {
            super::watch(
                Some(&path),
                windows::Win32::Foundation::HANDLE(event as _),
                || {
                    let _ = tx.send(read_full_width(&path).ok());
                },
            );
        });
        let wait_for = |value| {
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while let Ok(observed) =
                rx.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
            {
                if observed == Some(value) {
                    return true;
                }
            }
            false
        };
        let initial = wait_for(true);
        save_full_width(&dir, false).unwrap();
        let first = wait_for(false);
        save_full_width(&dir, true).unwrap();
        let replaced = wait_for(true);
        save_full_width(&dir, false).unwrap();
        let again = wait_for(false);
        std::fs::remove_file(dir.join("width.txt")).unwrap();
        let reset = wait_for(true);
        unsafe { SetEvent(exit.0).unwrap() };
        watcher.join().unwrap();
        assert!(initial && first && replaced && again && reset);
    }
}
