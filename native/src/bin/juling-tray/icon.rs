//! 工作列圖示、右鍵選單和隱藏視窗。
use crate::{
    instance::Handle,
    tools::{Launcher, Outcome, Tool, ALL},
};
use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::*},
        UI::{HiDpi::*, Shell::*, WindowsAndMessaging::*},
    },
};

const CLASS: PCWSTR = w!("JuLingTrayWindow");
const TITLE: &str = concat!("句翎注音 v", env!("CARGO_PKG_VERSION"));
const ICON: u32 = 1;
const CALLBACK: u32 = WM_APP + 1;
const NIN_KEYSELECT: u32 = NIN_SELECT + 1;
const RETRY: usize = 1;
const RETRY_MS: u32 = 2000;

pub type Notify = fn(NOTIFY_ICON_MESSAGE, &NOTIFYICONDATAW) -> bool;

pub fn shell(message: NOTIFY_ICON_MESSAGE, data: &NOTIFYICONDATAW) -> bool {
    unsafe { Shell_NotifyIconW(message, data) }.as_bool()
}

struct App {
    notify: Notify,
    icon_file: PathBuf,
    launcher: Launcher,
    taskbar_created: u32,
    image: Cell<HICON>,
    menu_open: Cell<bool>,
    closing: Cell<bool>,
}

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
}

fn fill(target: &mut [u16], text: &str) {
    let end = target.len() - 1;
    for (slot, unit) in target[..end].iter_mut().zip(text.encode_utf16()) {
        *slot = unit;
    }
}

fn data(window: HWND, flags: NOTIFY_ICON_DATA_FLAGS) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: ICON,
        uFlags: flags,
        uCallbackMessage: CALLBACK,
        ..Default::default()
    }
}

fn load_image(file: &Path, dpi: u32) -> HICON {
    unsafe {
        let (width, height) = (
            GetSystemMetricsForDpi(SM_CXSMICON, dpi),
            GetSystemMetricsForDpi(SM_CYSMICON, dpi),
        );
        LoadImageW(
            None,
            &HSTRING::from(file),
            IMAGE_ICON,
            width,
            height,
            LR_LOADFROMFILE,
        )
        .map(|image| HICON(image.0))
        .unwrap_or_default()
    }
}

impl App {
    /// 工作列還沒準備好時會失敗，稍後再試；重建或縮放改變時也走這裡。
    fn show(&self, window: HWND) {
        let image = load_image(&self.icon_file, unsafe { GetDpiForWindow(window) });
        let old = self.image.replace(image);
        let mut icon = data(window, NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP);
        icon.hIcon = if image.is_invalid() {
            unsafe { LoadIconW(None, IDI_APPLICATION) }.unwrap_or_default()
        } else {
            image
        };
        fill(&mut icon.szTip, TITLE);
        let shown = (self.notify)(NIM_ADD, &icon) || (self.notify)(NIM_MODIFY, &icon);
        if shown {
            icon.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            (self.notify)(NIM_SETVERSION, &icon);
        }
        unsafe {
            if shown {
                let _ = KillTimer(Some(window), RETRY);
            } else {
                SetTimer(Some(window), RETRY, RETRY_MS, None);
            }
            if !old.is_invalid() {
                let _ = DestroyIcon(old);
            }
        }
    }

    fn hide(&self, window: HWND) {
        self.closing.set(true);
        (self.notify)(NIM_DELETE, &data(window, NOTIFY_ICON_DATA_FLAGS(0)));
        let image = self.image.take();
        if !image.is_invalid() {
            unsafe {
                let _ = DestroyIcon(image);
            }
        }
    }

    fn balloon(&self, window: HWND, text: &str) {
        let mut icon = data(window, NIF_INFO);
        fill(&mut icon.szInfoTitle, "句翎注音");
        fill(&mut icon.szInfo, text);
        icon.dwInfoFlags = NIIF_WARNING | NIIF_RESPECT_QUIET_TIME;
        (self.notify)(NIM_MODIFY, &icon);
    }

    fn open(&self, window: HWND, tool: Tool) {
        if self.closing.get() {
            return;
        }
        match self.launcher.open(tool) {
            Outcome::Started(process) => unsafe {
                // 讓新視窗能出現在最前面。
                let _ = AllowSetForegroundWindow(process);
            },
            Outcome::Repeated => (),
            Outcome::StillRunning => {
                self.balloon(window, "上一次的操作還沒結束，請先完成已開啟的視窗。")
            }
            Outcome::Failed => self.balloon(
                window,
                "無法開啟。請從開始功能表開啟「句翎設定」，或重新安裝句翎。",
            ),
        }
    }

    fn menu(&self, window: HWND, at: WPARAM) {
        if self.closing.get() || self.menu_open.replace(true) {
            return;
        }
        let chosen = unsafe { pick(window, at) };
        self.menu_open.set(false);
        // 選單開著時可能已被要求結束。
        if self.closing.get() {
            return;
        }
        match chosen.ok().and_then(Tool::from_id) {
            Some(tool) => self.open(window, tool),
            None => {
                (self.notify)(NIM_SETFOCUS, &data(window, NOTIFY_ICON_DATA_FLAGS(0)));
            }
        }
    }
}

struct Menu(HMENU);

impl Drop for Menu {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyMenu(self.0);
        }
    }
}

unsafe fn build_menu() -> Result<Menu> {
    let menu = Menu(CreatePopupMenu()?);
    AppendMenuW(menu.0, MF_STRING | MF_GRAYED, 0, &HSTRING::from(TITLE))?;
    AppendMenuW(menu.0, MF_SEPARATOR, 0, None)?;
    for tool in ALL {
        if tool == Tool::Repair {
            AppendMenuW(menu.0, MF_SEPARATOR, 0, None)?;
        }
        AppendMenuW(
            menu.0,
            MF_STRING,
            tool as usize,
            &HSTRING::from(tool.label()),
        )?;
    }
    // 粗體表示左鍵會做的事。
    SetMenuDefaultItem(menu.0, Tool::Settings as u32, 0)?;
    Ok(menu)
}

fn point(at: WPARAM) -> (i32, i32) {
    // 副螢幕座標可能是負數。
    (at.0 as u16 as i16 as i32, (at.0 >> 16) as u16 as i16 as i32)
}

unsafe fn pick(window: HWND, at: WPARAM) -> Result<i32> {
    let menu = build_menu()?;
    // 沒有先取得前景，點選單外面不會關閉。
    let _ = SetForegroundWindow(window);
    let align = if GetSystemMetrics(SM_MENUDROPALIGNMENT) != 0 {
        TPM_RIGHTALIGN
    } else {
        TPM_LEFTALIGN
    };
    let (x, y) = point(at);
    let flags = align | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY;
    let chosen = TrackPopupMenuEx(menu.0, flags.0, x, y, window, None).0;
    let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
    Ok(chosen)
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // 選單會在裡面再收訊息，所以先複製出來，不佔住借用。
    let Some(app) = APP.with(|app| app.borrow().clone()) else {
        return DefWindowProcW(window, message, wparam, lparam);
    };
    match message {
        CALLBACK => match lparam.0 as u32 & 0xffff {
            NIN_SELECT | NIN_KEYSELECT => app.open(window, Tool::Settings),
            WM_CONTEXTMENU => app.menu(window, wparam),
            _ => (),
        },
        WM_TIMER if wparam.0 == RETRY => app.show(window),
        WM_QUERYENDSESSION => return LRESULT(1),
        WM_ENDSESSION => {
            // 登出被取消時要留著。
            if wparam.0 != 0 {
                let _ = DestroyWindow(window);
            }
        }
        WM_CLOSE => {
            let _ = EndMenu();
            let _ = DestroyWindow(window);
        }
        WM_DESTROY => {
            app.hide(window);
            PostQuitMessage(0);
        }
        _ if message == app.taskbar_created => app.show(window),
        _ => return DefWindowProcW(window, message, wparam, lparam),
    }
    LRESULT(0)
}

fn create(notify: Notify, dir: &Path) -> Result<HWND> {
    unsafe {
        let module = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: module,
            lpszClassName: CLASS,
            ..Default::default()
        };
        // 重複註冊沒關係，真正失敗時下面會建不出視窗。
        RegisterClassW(&class);
        let app = Rc::new(App {
            notify,
            icon_file: dir.join("JuLing.ico"),
            launcher: Launcher::new(dir.to_owned()),
            taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
            image: Cell::default(),
            menu_open: Cell::default(),
            closing: Cell::default(),
        });
        // 必須是最上層視窗，才收得到工作列重建和登出通知。
        let window = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            CLASS,
            &HSTRING::from(TITLE),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(module),
            None,
        )?;
        APP.with(|slot| slot.replace(Some(app.clone())));
        app.show(window);
        Ok(window)
    }
}

/// 顯示圖示，直到登出或收到結束要求。
pub fn run(notify: Notify, dir: &Path, exit: &Handle) -> Result<()> {
    let window = create(notify, dir)?;
    let (event, target) = (exit.0 .0 as isize, window.0 as isize);
    // 另用執行緒等待，選單開著時也能馬上結束。
    let watcher = std::thread::spawn(move || unsafe {
        WaitForSingleObject(HANDLE(event as _), INFINITE);
        let _ = PostMessageW(Some(HWND(target as _)), WM_CLOSE, WPARAM(0), LPARAM(0));
    });
    unsafe {
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        let _ = SetEvent(exit.0);
    }
    let _ = watcher.join();
    APP.with(|slot| slot.take());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        static CALLS: RefCell<Vec<(u32, String)>> = const { RefCell::new(Vec::new()) };
        static READY: Cell<bool> = const { Cell::new(true) };
    }

    /// 只記錄，不碰使用者的工作列。
    fn record(message: NOTIFY_ICON_MESSAGE, data: &NOTIFYICONDATAW) -> bool {
        let text = |units: &[u16]| {
            String::from_utf16_lossy(units)
                .trim_end_matches('\0')
                .to_owned()
        };
        let detail = if data.uFlags.contains(NIF_INFO) {
            text(&data.szInfo)
        } else {
            text(&data.szTip)
        };
        CALLS.with(|calls| calls.borrow_mut().push((message.0, detail)));
        READY.get()
    }

    fn calls() -> Vec<u32> {
        CALLS
            .take()
            .into_iter()
            .map(|(message, _)| message)
            .collect()
    }

    fn window() -> HWND {
        create(record, Path::new(r"C:\juling-tray-missing")).unwrap()
    }

    fn send(window: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
        unsafe { SendMessageW(window, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))).0 }
    }

    #[test]
    fn taskbar_restart_and_late_shell_restore_the_icon() {
        READY.set(false);
        let window = window();
        assert_eq!(calls(), [NIM_ADD.0, NIM_MODIFY.0]);
        assert!(unsafe { KillTimer(Some(window), RETRY) }.is_ok());
        READY.set(true);
        send(window, WM_TIMER, RETRY, 0);
        assert_eq!(calls(), [NIM_ADD.0, NIM_SETVERSION.0]);
        assert!(unsafe { KillTimer(Some(window), RETRY) }.is_err());
        let created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
        send(window, created, 0, 0);
        assert_eq!(calls(), [NIM_ADD.0, NIM_SETVERSION.0]);
        send(window, WM_CLOSE, 0, 0);
        assert_eq!(calls(), [NIM_DELETE.0]);
    }

    #[test]
    fn logoff_removes_the_icon_only_when_confirmed() {
        let window = window();
        calls();
        assert_eq!(send(window, WM_QUERYENDSESSION, 0, 0), 1);
        send(window, WM_ENDSESSION, 0, 0);
        assert_eq!(calls(), [0u32; 0]);
        assert!(unsafe { IsWindow(Some(window)) }.as_bool());
        send(window, WM_ENDSESSION, 1, 0);
        assert_eq!(calls(), [NIM_DELETE.0]);
        assert!(!unsafe { IsWindow(Some(window)) }.as_bool());
    }

    #[test]
    fn left_click_opens_settings_and_reports_failure() {
        let window = window();
        CALLS.take();
        send(window, CALLBACK, 0, NIN_SELECT as isize | (1 << 16));
        let calls = CALLS.take();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, NIM_MODIFY.0);
        assert!(calls[0].1.starts_with("無法開啟"));
        send(window, WM_CLOSE, 0, 0);
    }

    #[test]
    fn menu_lists_version_and_every_tool() {
        unsafe {
            let menu = build_menu().unwrap();
            let texts: Vec<_> = (0..GetMenuItemCount(Some(menu.0)))
                .map(|position| {
                    let mut text = [0; 64];
                    let length =
                        GetMenuStringW(menu.0, position as u32, Some(&mut text), MF_BYPOSITION);
                    String::from_utf16_lossy(&text[..length as usize])
                })
                .collect();
            assert_eq!(
                texts,
                [
                    TITLE,
                    "",
                    "開啟設定(&S)",
                    "話術庫(&L)",
                    "檢查更新(&U)",
                    "",
                    "一鍵重新啟用(&R)"
                ]
            );
            let state = GetMenuState(menu.0, 0, MF_BYPOSITION);
            assert_ne!(state & MF_GRAYED.0, 0);
            assert_eq!(
                GetMenuDefaultItem(menu.0, 0, GET_MENU_DEFAULT_ITEM_FLAGS(0)),
                Tool::Settings as u32
            );
        }
    }

    #[test]
    fn menu_position_keeps_negative_screens() {
        let at = WPARAM((-40i16 as u16 as usize) << 16 | (-1200i16 as u16 as usize));
        assert_eq!(point(at), (-1200, -40));
    }
}
