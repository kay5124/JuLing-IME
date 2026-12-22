//! 工作列圖示、右鍵選單和隱藏視窗。
use crate::{
    instance::Handle,
    preferences::{self, Preference, Shown},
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
/// 工作列圖示的編號，也是各自重試計時器的編號。
const ICON: u32 = 1;
const WIDTH_ICON: u32 = 2;
const CALLBACK: u32 = WM_APP + 1;
/// 中文標點偏好可能改變，不帶資料，收到後重新讀取。
const WIDTH_CHANGED: u32 = WM_APP + 3;
const NIN_KEYSELECT: u32 = NIN_SELECT + 1;
const RETRY_MS: u32 = 2000;
/// 不能和 Tool、Preference 的編號重複。
const CLEAR_MEMORY: i32 = 21;
const CLEAR_QUESTION: PCWSTR =
    w!("要清除選字記憶嗎？\n\n句翎記住的選字會全部刪除，無法復原。\n話術庫和其他設定不會變動。");
const CLEAR_FAILED: PCWSTR = w!("選字記憶沒有清除成功，請稍後再試一次。");

type Ask = fn(HWND, PCWSTR, MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT;

fn ask(window: HWND, text: PCWSTR, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    let style = style | MB_SETFOREGROUND;
    unsafe { MessageBoxW(Some(window), text, w!("句翎注音"), style) }
}

pub type Notify = fn(NOTIFY_ICON_MESSAGE, &NOTIFYICONDATAW) -> bool;

pub fn shell(message: NOTIFY_ICON_MESSAGE, data: &NOTIFYICONDATAW) -> bool {
    unsafe { Shell_NotifyIconW(message, data) }.as_bool()
}

struct Icon {
    id: u32,
    image: Cell<HICON>,
}

struct App {
    notify: Notify,
    dir: PathBuf,
    launcher: Launcher,
    settings: Option<PathBuf>,
    taskbar_created: u32,
    main: Icon,
    width: Icon,
    /// 第二顆圖示目前表示的標點；讀不到時是 `None`，不顯示圖示。
    full_width: Cell<Option<bool>>,
    /// 選單或確認視窗開著；兩者都會處理訊息，期間不能再開一個。
    menu_open: Cell<bool>,
    closing: Cell<bool>,
    ask: Cell<Ask>,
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

fn data(window: HWND, id: u32, flags: NOTIFY_ICON_DATA_FLAGS) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: id,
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

impl Icon {
    fn new(id: u32) -> Self {
        Self {
            id,
            image: Cell::default(),
        }
    }

    /// 工作列還沒準備好時會失敗，稍後再試；重建或縮放改變時也走這裡。
    fn show(&self, notify: Notify, window: HWND, file: &Path, tip: &str, update: bool) {
        let image = load_image(file, unsafe { GetDpiForWindow(window) });
        let old = self.image.replace(image);
        let flags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
        let mut icon = data(window, self.id, flags);
        icon.hIcon = if image.is_invalid() {
            unsafe { LoadIconW(None, IDI_APPLICATION) }.unwrap_or_default()
        } else {
            image
        };
        fill(&mut icon.szTip, tip);
        let modified = update && notify(NIM_MODIFY, &icon);
        if modified || notify(NIM_ADD, &icon) || (!update && notify(NIM_MODIFY, &icon)) {
            if !modified {
                icon.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                notify(NIM_SETVERSION, &icon);
            }
            unsafe {
                let _ = KillTimer(Some(window), self.id as usize);
            }
        } else {
            self.retry(window);
        }
        release(old);
    }

    fn retry(&self, window: HWND) {
        unsafe { SetTimer(Some(window), self.id as usize, RETRY_MS, None) };
    }

    fn hide(&self, notify: Notify, window: HWND) {
        notify(
            NIM_DELETE,
            &data(window, self.id, NOTIFY_ICON_DATA_FLAGS(0)),
        );
        release(self.image.take());
    }
}

fn release(image: HICON) {
    if !image.is_invalid() {
        unsafe {
            let _ = DestroyIcon(image);
        }
    }
}

impl App {
    fn show_main(&self, window: HWND) {
        let file = self.dir.join("JuLing.ico");
        self.main.show(self.notify, window, &file, TITLE, false);
    }

    /// 讀不到偏好時寧可不顯示，也不留著可能已經不對的「半／全」，稍後再讀。
    fn show_width(&self, window: HWND, force: bool) {
        let value = self
            .settings
            .as_deref()
            .and_then(|dir| juling_engine::read_full_width(dir).ok());
        let old = self.full_width.replace(value);
        if !force && value == old {
            return;
        }
        let Some(full) = value else {
            if old.is_some() {
                self.width.hide(self.notify, window);
            }
            if self.settings.is_some() {
                self.width.retry(window);
            }
            return;
        };
        let (file, name) = if full {
            ("JuLingFull.ico", "全形")
        } else {
            ("JuLingHalf.ico", "半形")
        };
        let tip = format!("中文標點：{name}\nShift + 空白鍵切換");
        self.width.show(
            self.notify,
            window,
            &self.dir.join(file),
            &tip,
            !force && old.is_some(),
        );
    }

    fn hide(&self, window: HWND) {
        self.closing.set(true);
        self.main.hide(self.notify, window);
        if self.full_width.take().is_some() {
            self.width.hide(self.notify, window);
        }
    }

    fn balloon(&self, window: HWND, text: &str) {
        let mut icon = data(window, ICON, NIF_INFO);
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

    fn menu(&self, window: HWND, icon: u32, at: WPARAM) {
        if self.closing.get() || self.menu_open.replace(true) {
            return;
        }
        let shown = preferences::read(self.settings.as_deref());
        let chosen = unsafe { pick(window, at, &shown) };
        self.menu_open.set(false);
        self.choose(window, icon, chosen.unwrap_or_default(), &shown);
    }

    /// `icon` 是開啟選單的那顆圖示，結束後把鍵盤焦點還給它。
    fn choose(&self, window: HWND, icon: u32, id: i32, shown: &Shown) {
        // 選單開著時可能已被要求結束。
        if self.closing.get() {
            return;
        }
        if let Some(tool) = Tool::from_id(id) {
            return self.open(window, tool);
        }
        if let Some(item) = Preference::from_id(id) {
            self.switch(window, item, shown);
        } else if id == CLEAR_MEMORY {
            self.clear_memory(window);
            if self.closing.get() {
                return;
            }
        }
        (self.notify)(NIM_SETFOCUS, &data(window, icon, NOTIFY_ICON_DATA_FLAGS(0)));
    }

    fn clear_memory(&self, window: HWND) {
        if self.menu_open.replace(true) {
            return;
        }
        let ask = self.ask.get();
        let style = MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING;
        let answer = ask(window, CLEAR_QUESTION, style);
        // 確認視窗開著時可能已被要求結束，視窗會跟著關閉。
        if !self.closing.get() {
            if answer == IDYES {
                let dir = self.settings.as_deref();
                if !dir.is_some_and(|dir| juling_engine::clear_memory(dir).is_ok()) {
                    // 通知可能被勿擾模式擋下，失敗一定要看得到。
                    ask(window, CLEAR_FAILED, MB_OK | MB_ICONERROR);
                }
            } else if answer.0 == 0 {
                self.balloon(window, "無法顯示確認視窗，選字記憶沒有清除。");
            }
        }
        self.menu_open.set(false);
    }

    /// 依使用者看到的勾選狀態切換；選單開著時別處改過，也以這次點選為準。
    fn switch(&self, window: HWND, item: Preference, shown: &Shown) {
        let value = shown
            .iter()
            .find_map(|(other, value)| value.filter(|_| *other == item));
        let saved = match (&self.settings, value) {
            (Some(dir), Some(value)) => item.save(dir, !value).is_ok(),
            _ => false,
        };
        if !saved {
            let name = item.name();
            self.balloon(window, &format!("無法儲存「{name}」，設定沒有變更。"));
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

unsafe fn build_menu(shown: &Shown) -> Result<Menu> {
    let menu = Menu(CreatePopupMenu()?);
    AppendMenuW(menu.0, MF_STRING | MF_GRAYED, 0, &HSTRING::from(TITLE))?;
    AppendMenuW(menu.0, MF_SEPARATOR, 0, None)?;
    for (item, value) in shown {
        let (state, note) = match value {
            Some(true) => (MF_CHECKED, ""),
            Some(false) => (MF_UNCHECKED, ""),
            None => (MF_GRAYED, "　目前無法使用"),
        };
        let text = format!("{}(&{}){note}", item.name(), item.key());
        AppendMenuW(
            menu.0,
            MF_STRING | state,
            *item as usize,
            &HSTRING::from(text),
        )?;
    }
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
    AppendMenuW(
        menu.0,
        MF_STRING,
        CLEAR_MEMORY as usize,
        w!("清除選字記憶…(&D)"),
    )?;
    // 粗體表示左鍵會做的事。
    SetMenuDefaultItem(menu.0, Tool::Settings as u32, 0)?;
    Ok(menu)
}

fn point(at: WPARAM) -> (i32, i32) {
    // 副螢幕座標可能是負數。
    (at.0 as u16 as i16 as i32, (at.0 >> 16) as u16 as i16 as i32)
}

unsafe fn pick(window: HWND, at: WPARAM, shown: &Shown) -> Result<i32> {
    let menu = build_menu(shown)?;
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
            WM_CONTEXTMENU => app.menu(window, (lparam.0 as u32) >> 16, wparam),
            _ => (),
        },
        WIDTH_CHANGED => app.show_width(window, false),
        WM_TIMER if wparam.0 == ICON as usize => app.show_main(window),
        WM_TIMER if wparam.0 == WIDTH_ICON as usize => app.show_width(window, true),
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
        _ if message == app.taskbar_created || message == WM_DPICHANGED => {
            app.show_main(window);
            app.show_width(window, true);
        }
        _ => return DefWindowProcW(window, message, wparam, lparam),
    }
    LRESULT(0)
}

fn create(notify: Notify, dir: &Path, settings: Option<PathBuf>) -> Result<HWND> {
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
            dir: dir.to_owned(),
            launcher: Launcher::new(dir.to_owned()),
            settings,
            taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
            main: Icon::new(ICON),
            width: Icon::new(WIDTH_ICON),
            full_width: Cell::default(),
            menu_open: Cell::default(),
            closing: Cell::default(),
            ask: Cell::new(ask),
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
        app.show_main(window);
        app.show_width(window, true);
        Ok(window)
    }
}

/// 顯示圖示，直到登出或收到結束要求。
pub fn run(notify: Notify, dir: &Path, settings: Option<PathBuf>, exit: &Handle) -> Result<()> {
    let window = create(notify, dir, settings.clone())?;
    let (event, target) = (exit.0 .0 as isize, window.0 as isize);
    // 另用執行緒等待，選單開著時也能馬上結束。
    let watcher = std::thread::spawn(move || unsafe {
        crate::width_watch::watch(settings.as_deref(), HANDLE(event as _), || {
            let _ = PostMessageW(Some(HWND(target as _)), WIDTH_CHANGED, WPARAM(0), LPARAM(0));
        });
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
    use crate::preferences::tests::Folder;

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
        create(record, Path::new(r"C:\juling-tray-missing"), None).unwrap()
    }

    fn choose(window: HWND, id: i32, shown: &Shown) -> Vec<(u32, String)> {
        CALLS.take();
        let app = APP.with(|app| app.borrow().clone()).unwrap();
        app.choose(window, ICON, id, shown);
        CALLS.take()
    }

    const HALF_TIP: &str = "中文標點：半形\nShift + 空白鍵切換";
    const FULL_TIP: &str = "中文標點：全形\nShift + 空白鍵切換";

    /// 只記錄第二顆圖示，橘色句一律成功。
    fn record_width(message: NOTIFY_ICON_MESSAGE, data: &NOTIFYICONDATAW) -> bool {
        data.uID != WIDTH_ICON || record(message, data)
    }

    fn record_main(message: NOTIFY_ICON_MESSAGE, data: &NOTIFYICONDATAW) -> bool {
        data.uID != ICON || record(message, data)
    }

    fn open(notify: Notify, dir: &Path, settings: &Path) -> HWND {
        create(notify, dir, Some(settings.to_owned())).unwrap()
    }

    fn shown(tip: &str) -> Vec<(u32, String)> {
        vec![(NIM_ADD.0, tip.into()), (NIM_SETVERSION.0, tip.into())]
    }

    fn removed() -> Vec<(u32, String)> {
        vec![(NIM_DELETE.0, String::new())]
    }

    fn retrying(window: HWND, id: u32) -> bool {
        unsafe { KillTimer(Some(window), id as usize) }.is_ok()
    }

    #[test]
    fn width_icon_follows_the_saved_punctuation() {
        let folder = Folder::new("width");
        let window = open(record, Path::new(r"C:\juling-tray-missing"), &folder.0);
        // 缺檔是全形；橘色句先出現，內容不變。
        assert_eq!(CALLS.take(), [shown(TITLE), shown(FULL_TIP)].concat());
        for (full, tip) in [
            (true, None),
            (false, Some(HALF_TIP)),
            (true, Some(FULL_TIP)),
        ] {
            juling_engine::save_full_width(&folder.0, full).unwrap();
            send(window, WIDTH_CHANGED, 0, 0);
            let changes = CALLS.take();
            if let Some(tip) = tip {
                assert_eq!(changes, [(NIM_MODIFY.0, tip.into())]);
            } else {
                assert!(changes.is_empty());
            }
            send(window, WIDTH_CHANGED, 0, 0);
            assert!(CALLS.take().is_empty());
        }
        send(window, WM_CLOSE, 0, 0);
        assert_eq!(CALLS.take(), [removed(), removed()].concat());
    }

    #[test]
    fn unreadable_punctuation_is_never_shown_as_half_or_full() {
        let folder = Folder::new("width-unreadable");
        let file = folder.0.join("width.txt");
        std::fs::write(&file, "?").unwrap();
        let window = open(
            record_width,
            Path::new(r"C:\juling-tray-missing"),
            &folder.0,
        );
        assert!(CALLS.take().is_empty());
        assert!(retrying(window, WIDTH_ICON));
        std::fs::write(&file, "full").unwrap();
        send(window, WM_TIMER, WIDTH_ICON as usize, 0);
        assert_eq!(CALLS.take(), shown(FULL_TIP));
        assert!(!retrying(window, WIDTH_ICON));

        std::fs::write(&file, "?").unwrap();
        send(window, WIDTH_CHANGED, 0, 0);
        assert_eq!(CALLS.take(), removed());
        send(window, WIDTH_CHANGED, 0, 0);
        send(window, WM_TIMER, WIDTH_ICON as usize, 0);
        assert!(CALLS.take().is_empty());
        std::fs::write(&file, "half").unwrap();
        send(window, WIDTH_CHANGED, 0, 0);
        assert_eq!(CALLS.take(), shown(HALF_TIP));
        assert!(!retrying(window, WIDTH_ICON));

        std::fs::write(&file, "?").unwrap();
        send(window, WIDTH_CHANGED, 0, 0);
        CALLS.take();
        send(window, WM_CLOSE, 0, 0);
        assert!(CALLS.take().is_empty());
    }

    #[test]
    fn each_icon_retries_alone_and_both_return_after_taskbar_restart() {
        let folder = Folder::new("width-retry");
        let missing = Path::new(r"C:\juling-tray-missing");
        for (notify, failed, other, tip) in [
            (record_width as Notify, WIDTH_ICON, ICON, FULL_TIP),
            (record_main, ICON, WIDTH_ICON, TITLE),
        ] {
            READY.set(false);
            let window = open(notify, missing, &folder.0);
            assert_eq!(calls(), [NIM_ADD.0, NIM_MODIFY.0]);
            assert!(!retrying(window, other));
            assert!(retrying(window, failed));
            READY.set(true);
            send(window, WM_TIMER, other as usize, 0);
            assert!(CALLS.take().is_empty());
            send(window, WM_TIMER, failed as usize, 0);
            assert_eq!(CALLS.take(), shown(tip));
            assert!(!retrying(window, failed));
            send(window, WM_CLOSE, 0, 0);
            CALLS.take();
        }
        let window = open(record, missing, &folder.0);
        CALLS.take();
        // 重建時順便更新漏掉的變更。
        juling_engine::save_full_width(&folder.0, true).unwrap();
        let created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
        send(window, created, 0, 0);
        assert_eq!(CALLS.take(), [shown(TITLE), shown(FULL_TIP)].concat());
        send(window, WM_DPICHANGED, 0, 0);
        assert_eq!(CALLS.take(), [shown(TITLE), shown(FULL_TIP)].concat());
        send(window, WM_CLOSE, 0, 0);
    }

    #[test]
    fn width_icon_opens_settings_and_takes_focus_back_without_switching() {
        let folder = Folder::new("width-click");
        let window = open(record, Path::new(r"C:\juling-tray-missing"), &folder.0);
        CALLS.take();
        let click = NIN_SELECT as isize | ((WIDTH_ICON as isize) << 16);
        send(window, CALLBACK, 0, click);
        let calls = CALLS.take();
        assert_eq!(calls.len(), 1);
        assert!(calls[0].1.starts_with("無法開啟"));
        assert!(!folder.0.join("width.txt").exists());
        send(window, WM_CLOSE, 0, 0);

        let window = open(
            record_width,
            Path::new(r"C:\juling-tray-missing"),
            &folder.0,
        );
        CALLS.take();
        let app = APP.with(|app| app.borrow().clone()).unwrap();
        app.choose(window, WIDTH_ICON, 0, &preferences::read(None));
        assert_eq!(calls_of_focus(), 1);
        app.choose(window, ICON, 0, &preferences::read(None));
        assert_eq!(calls_of_focus(), 0);
        send(window, WM_CLOSE, 0, 0);
    }

    fn calls_of_focus() -> usize {
        let calls = calls();
        assert!(calls.iter().all(|call| *call == NIM_SETFOCUS.0));
        calls.len()
    }

    /// 16×16 全透明的最小圖示檔。
    fn write_icon(file: &Path) {
        let mut bytes = vec![0, 0, 1, 0, 1, 0, 16, 16, 0, 0, 1, 0, 32, 0];
        bytes.extend((40u32 + 16 * 16 * 4 + 16 * 4).to_le_bytes());
        bytes.extend(22u32.to_le_bytes());
        for value in [40u32, 16, 32, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.resize(bytes.len() + 16 * 16 * 4, 0);
        bytes.resize(bytes.len() + 16 * 4, 0xff);
        std::fs::write(file, bytes).unwrap();
    }

    fn alive(image: HICON) -> bool {
        unsafe { CopyIcon(image).map(|copy| DestroyIcon(copy)) }.is_ok()
    }

    #[test]
    fn each_width_uses_its_own_file_and_releases_the_old_image() {
        let folder = Folder::new("width-image");
        let half = folder.0.join("JuLingHalf.ico");
        let full = folder.0.join("JuLingFull.ico");
        write_icon(&full);
        let window = open(record, &folder.0, &folder.0);
        let app = APP.with(|app| app.borrow().clone()).unwrap();
        assert!(app.main.image.get().is_invalid());
        let first = app.width.image.get();
        assert!(alive(first));

        std::fs::remove_file(&full).unwrap();
        write_icon(&half);
        juling_engine::save_full_width(&folder.0, false).unwrap();
        send(window, WIDTH_CHANGED, 0, 0);
        let second = app.width.image.get();
        assert!(alive(second) && !alive(first));

        std::fs::write(folder.0.join("width.txt"), "?").unwrap();
        send(window, WIDTH_CHANGED, 0, 0);
        assert!(app.width.image.get().is_invalid() && !alive(second));

        juling_engine::save_full_width(&folder.0, false).unwrap();
        send(window, WIDTH_CHANGED, 0, 0);
        let last = app.width.image.get();
        assert!(alive(last));
        send(window, WM_CLOSE, 0, 0);
        assert!(app.width.image.get().is_invalid() && !alive(last));
    }

    #[test]
    fn switches_follow_the_check_the_user_saw() {
        let folder = Folder::new("menu");
        let dir = Some(folder.0.clone());
        let window = create(record, Path::new(r"C:\juling-tray-missing"), dir).unwrap();
        let read = || preferences::read(Some(&folder.0));
        let id = Preference::Simplified as i32;
        let shown = read();
        assert_eq!(choose(window, 0, &shown)[0].0, NIM_SETFOCUS.0);
        assert_eq!(read(), shown);
        for _ in 0..2 {
            let calls = choose(window, id, &shown);
            assert_eq!(calls.len(), 1);
            assert_eq!(calls[0].0, NIM_SETFOCUS.0);
            assert_eq!(read()[0].1, Some(true));
        }
        choose(window, id, &read());
        assert_eq!(read(), shown);
        send(window, WM_CLOSE, 0, 0);
        assert!(choose(window, id, &shown).is_empty());
        assert_eq!(read(), shown);
    }

    #[test]
    fn a_failed_switch_is_reported_and_changes_nothing() {
        let folder = Folder::new("failed");
        let width = folder.0.join("width.txt");
        std::fs::write(&width, "?").unwrap();
        // 用資料夾佔住檔名，讓儲存一定失敗。
        let mode = folder.0.join("mode.txt");
        std::fs::create_dir(&mode).unwrap();
        let dir = Some(folder.0.clone());
        let window = create(record, Path::new(r"C:\juling-tray-missing"), dir).unwrap();
        let mut shown = preferences::read(Some(&folder.0));
        assert_eq!((shown[0].1, shown[1].1), (None, None));
        shown[0].1 = Some(false);
        for (item, name) in [
            (Preference::Simplified, "簡體輸出"),
            (Preference::FullWidth, "全形標點"),
        ] {
            let calls = choose(window, item as i32, &shown);
            assert_eq!(calls[0].0, NIM_MODIFY.0);
            assert!(calls[0].1.contains(name));
        }
        assert_eq!(std::fs::read_to_string(width).unwrap(), "?");
        assert!(mode.is_dir());
        send(window, WM_CLOSE, 0, 0);
    }

    thread_local! {
        static ANSWER: Cell<MESSAGEBOX_RESULT> = const { Cell::new(IDNO) };
        static ASKED: RefCell<Vec<(String, MESSAGEBOX_STYLE)>> = const { RefCell::new(Vec::new()) };
    }

    /// 代替真正的確認視窗，只記錄內容。
    fn answer(_: HWND, text: PCWSTR, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
        let text = unsafe { text.to_string() }.unwrap();
        ASKED.with_borrow_mut(|asked| asked.push((text, style)));
        ANSWER.get()
    }

    fn close_then_yes(window: HWND, _: PCWSTR, _: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
        send(window, WM_CLOSE, 0, 0);
        IDYES
    }

    fn set_ask(ask: Ask) {
        APP.with_borrow(|app| app.as_ref().unwrap().ask.set(ask));
    }

    #[test]
    fn memory_is_cleared_only_after_an_explicit_yes() {
        let folder = Folder::new("clear");
        let file = folder.0.join("selection-memory.txt");
        let saved = "off\t3\nabcd\t中文\n";
        std::fs::write(&file, saved).unwrap();
        let read = || std::fs::read_to_string(&file).unwrap();
        let dir = Some(folder.0.clone());
        let window = create(record, Path::new(r"C:\juling-tray-missing"), dir).unwrap();
        set_ask(answer);
        let shown = preferences::read(Some(&folder.0));
        for reply in [IDNO, IDCANCEL] {
            ANSWER.set(reply);
            let calls = choose(window, CLEAR_MEMORY, &shown);
            assert_eq!(calls.len(), 1);
            assert_eq!(calls[0].0, NIM_SETFOCUS.0);
            assert_eq!(read(), saved);
        }
        ANSWER.set(MESSAGEBOX_RESULT(0));
        let calls = choose(window, CLEAR_MEMORY, &shown);
        assert!(calls[0].1.contains("沒有清除"));
        assert_eq!(read(), saved);
        let asked = ASKED.take();
        assert_eq!(asked.len(), 3);
        for (text, style) in asked {
            assert!(text.contains("話術庫和其他設定不會變動"));
            assert!(style.contains(MB_YESNO | MB_DEFBUTTON2));
        }
        ANSWER.set(IDYES);
        choose(window, CLEAR_MEMORY, &shown);
        assert_eq!(ASKED.take().len(), 1);
        assert_eq!(read(), "off\t4\n");

        std::fs::write(&file, saved).unwrap();
        set_ask(close_then_yes);
        choose(window, CLEAR_MEMORY, &shown);
        assert_eq!(read(), saved);
    }

    #[test]
    fn a_failed_clear_is_reported() {
        let folder = Folder::new("clear-failed");
        // 用資料夾佔住檔名，讓清除一定失敗。
        std::fs::create_dir(folder.0.join("selection-memory.txt")).unwrap();
        for dir in [Some(folder.0.clone()), None] {
            let window = create(record, Path::new(r"C:\juling-tray-missing"), dir).unwrap();
            set_ask(answer);
            ANSWER.set(IDYES);
            choose(window, CLEAR_MEMORY, &preferences::read(None));
            let asked = ASKED.take();
            assert_eq!(asked.len(), 2);
            assert!(asked[1].0.contains("沒有清除成功"));
            send(window, WM_CLOSE, 0, 0);
        }
    }

    fn send(window: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
        unsafe { SendMessageW(window, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))).0 }
    }

    #[test]
    fn taskbar_restart_and_late_shell_restore_the_icon() {
        READY.set(false);
        let window = window();
        assert_eq!(calls(), [NIM_ADD.0, NIM_MODIFY.0]);
        assert!(retrying(window, ICON));
        READY.set(true);
        send(window, WM_TIMER, ICON as usize, 0);
        assert_eq!(calls(), [NIM_ADD.0, NIM_SETVERSION.0]);
        assert!(!retrying(window, ICON));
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
    fn menu_lists_version_switches_and_every_tool() {
        unsafe {
            let values = [
                Some(true),
                Some(false),
                Some(true),
                Some(false),
                None,
                Some(true),
                Some(true),
            ];
            let mut shown = preferences::read(None);
            for (slot, value) in shown.iter_mut().zip(values) {
                slot.1 = value;
            }
            let menu = build_menu(&shown).unwrap();
            for (item, value) in shown {
                let state = GetMenuState(menu.0, item as u32, MF_BYCOMMAND);
                assert_eq!(state & MF_CHECKED.0 != 0, value == Some(true));
                assert_eq!(state & MF_GRAYED.0 != 0, value.is_none());
            }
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
                    "簡體輸出(&C)",
                    "全形標點(&W)",
                    "自動選字(&A)",
                    "中英混打(&M)",
                    "即時預測(&P)　目前無法使用",
                    "橫排候選(&H)",
                    "選字記憶(&E)",
                    "",
                    "開啟設定(&S)",
                    "話術庫(&L)",
                    "檢查更新(&U)",
                    "",
                    "一鍵重新啟用(&R)",
                    "清除選字記憶…(&D)"
                ]
            );
            let mut keys: Vec<_> = texts
                .iter()
                .filter_map(|text| text.split_once('&')?.1.chars().next())
                .collect();
            let count = keys.len();
            keys.sort_unstable();
            keys.dedup();
            assert_eq!(keys.len(), count);
            assert!(Tool::from_id(CLEAR_MEMORY).is_none());
            assert!(Preference::from_id(CLEAR_MEMORY).is_none());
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
