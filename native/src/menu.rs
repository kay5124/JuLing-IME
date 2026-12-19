use super::*;
use crate::service::State;
use std::rc::Rc;
use windows::Win32::{
    Graphics::Gdi::HBITMAP,
    UI::{Input::KeyboardAndMouse::GetFocus, WindowsAndMessaging::*},
};

/// BTN_MENU 只有左鍵會由系統展開；BTN_BUTTON 左右鍵都會送進 OnClick。
const STYLE: u32 = TF_LBI_STYLE_BTN_BUTTON | TF_LBI_STYLE_SHOWNINTRAY;

const CLEAR_QUESTION: PCWSTR =
    w!("要清除選字記憶嗎？\n\n句翎記住的選字會全部刪除，無法復原。\n話術庫和其他設定不會變動。");
const CLEAR_FAILED: PCWSTR = w!("選字記憶沒有清除成功，請稍後再試一次。");
const CLEAR_UNASKED: &str =
    "無法顯示確認視窗，選字記憶沒有清除。\n請改從工作列的橘色「句」圖示清除。";
const MEMORY_FAILED: &str = "無法儲存「選字記憶」，設定沒有變更。";

type Ask = fn(PCWSTR, MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT;

fn ask(text: PCWSTR, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    unsafe {
        let focus = GetFocus();
        let owner = (!focus.is_invalid()).then(|| GetAncestor(focus, GA_ROOT));
        let style = style | MB_TASKMODAL | MB_SETFOREGROUND;
        MessageBoxW(owner, text, w!("句翎注音"), style)
    }
}

#[implement(ITfLangBarItemButton, ITfSource)]
pub struct Menu {
    _life: Lifetime,
    state: Rc<State>,
    /// 選單或確認視窗開著；兩者都會處理訊息，期間不能再開一個。
    tracking: std::cell::Cell<bool>,
    ask: Ask,
}

impl Menu {
    pub fn new(state: Rc<State>) -> Self {
        Self {
            _life: Lifetime::new(),
            state,
            tracking: std::cell::Cell::new(false),
            ask,
        }
    }

    fn change_memory(
        &self,
        save: impl FnOnce(&std::path::Path) -> std::io::Result<()>,
    ) -> std::io::Result<()> {
        self.state
            .engine
            .try_borrow_mut()
            .map_err(|_| std::io::ErrorKind::ResourceBusy)?
            .change_memory(save)
    }

    fn toggle_memory(&self) -> Result<()> {
        let enabled = !self.status()?.memory;
        if self
            .change_memory(|dir| juling_engine::save_memory(dir, enabled))
            .is_err()
        {
            self.state.popup.show(MEMORY_FAILED, None);
        }
        Ok(())
    }

    /// 確認視窗開著時不能借用引擎。回傳需要改用候選窗顯示的說明。
    fn clear_memory(&self) -> Option<&'static str> {
        if self.tracking.replace(true) {
            return None;
        }
        let answer = (self.ask)(CLEAR_QUESTION, MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING);
        if answer == IDYES && self.change_memory(juling_engine::clear_memory).is_err() {
            (self.ask)(CLEAR_FAILED, MB_OK | MB_ICONERROR);
        }
        self.tracking.set(false);
        (answer.0 == 0).then_some(CLEAR_UNASKED)
    }

    fn status(&self) -> Result<Status> {
        let mut engine = self
            .state
            .engine
            .try_borrow_mut()
            .map_err(|_| Error::from(E_UNEXPECTED))?;
        engine.refresh_mode();
        Ok(Status {
            simple: engine.simplified(),
            auto: engine.auto_select(),
            mixed: engine.mixed_input(),
            prediction: engine.prediction(),
            horizontal: engine.horizontal(),
            memory: engine.memory_enabled(),
            english: self.state.english.get(),
            width: engine.width_label(),
            version: engine.version().to_owned(),
        })
    }
}

struct Status {
    mixed: bool,
    prediction: bool,
    horizontal: bool,
    memory: bool,
    simple: bool,
    auto: bool,
    english: bool,
    width: &'static str,
    version: String,
}

struct Item {
    id: u32,
    flags: u32,
    text: String,
}

impl Status {
    fn items(&self) -> Vec<Item> {
        let checked = |flag: bool| if flag { TF_LBMENUF_CHECKED } else { 0 };
        let width = format!("目前{}標點　Shift + 空白鍵", self.width);
        let version = format!("句翎設定…　引擎 v{}", self.version);
        [
            (1, checked(self.simple), "簡體輸出　Ctrl+Shift+G"),
            (5, 0, width.as_str()),
            (4, checked(self.auto), "自動選字"),
            (8, checked(self.mixed), "中英混打"),
            (9, checked(self.prediction), "即時預測　Tab"),
            (10, checked(self.horizontal), "橫排候選"),
            (11, checked(self.memory), "選字記憶"),
            (3, checked(self.english), "英文輸入　Shift"),
            (0, TF_LBMENUF_SEPARATOR, ""),
            (2, 0, "編輯話術庫…　Ctrl+Shift+;"),
            (6, 0, version.as_str()),
            (7, 0, "檢查更新…"),
            (0, TF_LBMENUF_SEPARATOR, ""),
            (12, 0, "清除選字記憶…"),
        ]
        .map(|(id, flags, text)| Item {
            id,
            flags,
            text: text.into(),
        })
        .into()
    }
}

fn fill(menu: &ITfMenu, items: &[Item]) -> Result<()> {
    for item in items {
        unsafe {
            menu.AddMenuItem(
                item.id,
                item.flags,
                HBITMAP::default(),
                HBITMAP::default(),
                &item.text.encode_utf16().collect::<Vec<_>>(),
                &mut None,
            )?;
        }
    }
    Ok(())
}

fn native_menu(items: &[Item]) -> Result<Owned<HMENU>> {
    unsafe {
        let menu = Owned::new(CreatePopupMenu()?);
        for item in items {
            let mut flags = MF_STRING;
            if item.flags & TF_LBMENUF_SEPARATOR != 0 {
                flags = MF_SEPARATOR;
            }
            if item.flags & TF_LBMENUF_CHECKED != 0 {
                flags |= MF_CHECKED;
            }
            AppendMenuW(
                *menu,
                flags,
                item.id as usize,
                &HSTRING::from(item.text.as_str()),
            )?;
        }
        Ok(menu)
    }
}

/// 優先借用正在輸入的視窗。沒有焦點視窗時才讓隱藏視窗接收選單外的點擊。
struct Owner {
    hwnd: HWND,
    created: bool,
}

impl Owner {
    unsafe fn new(focus: HWND) -> Result<Self> {
        if !focus.is_invalid() {
            return Ok(Self {
                hwnd: focus,
                created: false,
            });
        }
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("STATIC"),
            w!(""),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            None,
            None,
        )?;
        Ok(Self {
            hwnd,
            created: true,
        })
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        if self.created {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

/// 回傳選到的項目編號，取消時為 0。
unsafe fn track(menu: HMENU, at: POINT, area: Option<RECT>) -> Result<u32> {
    let owner = Owner::new(GetFocus())?;
    let exclude = area.map(|rect| TPMPARAMS {
        cbSize: size_of::<TPMPARAMS>() as u32,
        rcExclude: rect,
    });
    let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_VERTICAL;
    if owner.created {
        let _ = SetForegroundWindow(owner.hwnd);
    }
    let picked = TrackPopupMenuEx(
        menu,
        flags.0,
        at.x,
        at.y,
        owner.hwnd,
        exclude.as_ref().map(std::ptr::from_ref),
    );
    let _ = PostMessageW(Some(owner.hwnd), WM_NULL, WPARAM(0), LPARAM(0));
    Ok(picked.0 as u32)
}

impl ITfLangBarItem_Impl for Menu_Impl {
    fn GetInfo(&self, p: *mut TF_LANGBARITEMINFO) -> Result<()> {
        if p.is_null() {
            return Err(E_POINTER.into());
        }
        let mut info = TF_LANGBARITEMINFO {
            clsidService: self.state.class,
            guidItem: GUID_LBI_INPUTMODE,
            dwStyle: STYLE,
            ..Default::default()
        };
        for (out, c) in info
            .szDescription
            .iter_mut()
            .zip(DISPLAY_NAME.encode_utf16())
        {
            *out = c
        }
        unsafe {
            *p = info;
        }
        Ok(())
    }
    fn GetStatus(&self) -> Result<u32> {
        Ok(0)
    }
    fn Show(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
    fn GetTooltipString(&self) -> Result<BSTR> {
        let width = self
            .state
            .engine
            .try_borrow()
            .map_err(|_| E_UNEXPECTED)?
            .width_label();
        Ok(BSTR::from(
            format!("{DISPLAY_NAME}　{width}標點　Shift + 空白鍵").as_str(),
        ))
    }
}

impl ITfLangBarItemButton_Impl for Menu_Impl {
    fn OnClick(&self, _: TfLBIClick, at: &POINT, area: *const RECT) -> Result<()> {
        let menu = native_menu(&self.status()?.items())?;
        if self.tracking.replace(true) {
            return Ok(());
        }
        let result = unsafe { track(*menu, *at, area.as_ref().copied()) };
        self.tracking.set(false);
        let id = result?;
        // 選單開著時仍會處理訊息，輸入法可能已被切走。
        if id == 0 || self.state.manager.borrow().is_none() {
            return Ok(());
        }
        self.OnMenuSelect(id)
    }
    fn InitMenu(&self, menu: Ref<ITfMenu>) -> Result<()> {
        fill(menu.ok()?, &self.status()?.items())
    }
    fn OnMenuSelect(&self, id: u32) -> Result<()> {
        match id {
            1 => self.state.toggle(),
            2 => self.state.edit(),
            4 => self.state.toggle_auto_select(),
            5 => self.state.toggle_width(),
            6 => self.state.settings(),
            7 => self.state.check_update(),
            8 => self.state.change(juling_engine::Engine::toggle_mixed_input),
            9 => self.state.change(juling_engine::Engine::toggle_prediction),
            10 => self.state.change(juling_engine::Engine::toggle_horizontal),
            11 => self.toggle_memory()?,
            12 => {
                if let Some(text) = self.clear_memory() {
                    self.state.popup.show(text, None);
                }
            }
            3 => {
                self.state.reset();
                self.state.change_language();
            }
            _ => return Err(E_INVALIDARG.into()),
        }
        Ok(())
    }
    fn GetIcon(&self) -> Result<HICON> {
        let name = if self.state.english.get()
            || self
                .state
                .engine
                .try_borrow()
                .is_ok_and(|e| e.english_segment())
        {
            "eng.ico"
        } else if self
            .state
            .engine
            .try_borrow()
            .map_err(|_| E_UNEXPECTED)?
            .simplified()
        {
            "simC.ico"
        } else {
            "traC.ico"
        };
        let path = unsafe { crate::registration::installed_path(name)? };
        let file = HSTRING::from_wide(&path);
        unsafe { LoadImageW(None, &file, IMAGE_ICON, 16, 16, LR_LOADFROMFILE).map(|h| HICON(h.0)) }
    }
    fn GetText(&self) -> Result<BSTR> {
        let engine = self.state.engine.try_borrow().map_err(|_| E_UNEXPECTED)?;
        let language = if self.state.english.get() || engine.english_segment() {
            "英"
        } else if engine.simplified() {
            "簡"
        } else {
            "繁"
        };
        let width = if engine.full_width() { "全" } else { "半" };
        Ok(BSTR::from(format!("{language}{width}").as_str()))
    }
}

impl ITfSource_Impl for Menu_Impl {
    fn AdviseSink(&self, iid: *const GUID, object: Ref<IUnknown>) -> Result<u32> {
        if iid.is_null() || unsafe { *iid } != ITfLangBarItemSink::IID {
            return Err(E_NOINTERFACE.into());
        }
        self.state.sink.replace(Some(object.ok()?.cast()?));
        Ok(1)
    }
    fn UnadviseSink(&self, cookie: u32) -> Result<()> {
        if cookie != 1 {
            return Err(E_INVALIDARG.into());
        }
        self.state.sink.take();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    type Entry = (u32, u32, String);

    #[implement(ITfMenu)]
    struct Recorder(Rc<RefCell<Vec<Entry>>>);

    impl ITfMenu_Impl for Recorder_Impl {
        fn AddMenuItem(
            &self,
            id: u32,
            flags: u32,
            _: HBITMAP,
            _: HBITMAP,
            text: &PCWSTR,
            len: u32,
            _: OutRef<ITfMenu>,
        ) -> Result<()> {
            let text = unsafe { std::slice::from_raw_parts(text.0, len as usize) };
            self.0
                .borrow_mut()
                .push((id, flags, String::from_utf16_lossy(text)));
            Ok(())
        }
    }

    fn status(on: bool) -> Status {
        Status {
            mixed: on,
            prediction: !on,
            horizontal: on,
            memory: !on,
            simple: on,
            auto: !on,
            english: on,
            version: "0.6.9".into(),
            width: if on { "全形" } else { "半形" },
        }
    }

    fn read(menu: HMENU) -> Vec<Entry> {
        let count = unsafe { GetMenuItemCount(Some(menu)) };
        (0..count)
            .map(|index| unsafe {
                let mut text = [0; 128];
                let len = GetMenuStringW(menu, index as u32, Some(&mut text), MF_BYPOSITION);
                let state = MENU_ITEM_FLAGS(GetMenuState(menu, index as u32, MF_BYPOSITION));
                let mut flags = 0;
                if state.contains(MF_SEPARATOR) {
                    flags |= TF_LBMENUF_SEPARATOR;
                }
                if state.contains(MF_CHECKED) {
                    flags |= TF_LBMENUF_CHECKED;
                }
                (
                    GetMenuItemID(menu, index),
                    flags,
                    String::from_utf16_lossy(&text[..len as usize]),
                )
            })
            .collect()
    }

    #[test]
    fn both_mouse_buttons_reach_on_click() {
        assert_ne!(STYLE & TF_LBI_STYLE_BTN_BUTTON, 0);
        assert_ne!(STYLE & TF_LBI_STYLE_SHOWNINTRAY, 0);
        assert_eq!(STYLE & TF_LBI_STYLE_BTN_MENU, 0);
    }

    #[test]
    fn native_and_tsf_menus_have_the_same_items() -> Result<()> {
        for on in [false, true] {
            let items = status(on).items();
            let native = native_menu(&items)?;
            let recorded = Rc::new(RefCell::default());
            fill(&Recorder(recorded.clone()).into(), &items)?;
            let entries = read(*native);
            assert_eq!(entries, *recorded.borrow());

            let ids: Vec<_> = entries.iter().map(|entry| entry.0).collect();
            assert_eq!(ids, [1, 5, 4, 8, 9, 10, 11, 3, 0, 2, 6, 7, 0, 12]);
            let checked: Vec<_> = entries
                .iter()
                .filter(|entry| entry.1 == TF_LBMENUF_CHECKED)
                .map(|entry| entry.0)
                .collect();
            let expected = if on {
                vec![1, 8, 10, 3]
            } else {
                vec![4, 9, 11]
            };
            assert_eq!(checked, expected);
            assert!(entries[1].2.contains(status(on).width));
            assert_eq!(entries[5].2, "橫排候選");
            assert_eq!(entries[6].2, "選字記憶");
            assert_eq!(entries[8].1, TF_LBMENUF_SEPARATOR);
            assert!(entries[10].2.ends_with("0.6.9"));
            assert_eq!(entries[12].1, TF_LBMENUF_SEPARATOR);
            assert_eq!(entries[13].2, "清除選字記憶…");
        }
        Ok(())
    }

    thread_local! {
        static ANSWER: std::cell::Cell<MESSAGEBOX_RESULT> = const { std::cell::Cell::new(IDNO) };
        static ASKED: RefCell<Vec<(String, MESSAGEBOX_STYLE)>> = const { RefCell::new(Vec::new()) };
    }

    /// 代替真正的確認視窗，只記錄內容。
    fn answer(text: PCWSTR, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
        let text = unsafe { text.to_string() }.unwrap();
        ASKED.with_borrow_mut(|asked| asked.push((text, style)));
        ANSWER.get()
    }

    struct Folder(std::path::PathBuf);

    impl Folder {
        fn new(test: &str) -> Self {
            let name = format!("juling-menu-{}-{test}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            std::fs::create_dir(&dir).unwrap();
            Self(dir)
        }

        fn file(&self) -> std::path::PathBuf {
            self.0.join("selection-memory.txt")
        }

        fn menu(&self) -> Menu {
            let state = crate::service::Tip::test_state();
            let runtime = crate::bridge::Runtime::new(self.0.clone());
            state.engine.replace(runtime);
            let mut menu = Menu::new(state);
            menu.ask = answer;
            menu
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn memory_switch_is_saved_and_rereads_changes_from_the_other_menu() {
        let folder = Folder::new("switch");
        let menu = folder.menu();
        assert!(menu.status().unwrap().memory);
        menu.toggle_memory().unwrap();
        assert!(!juling_engine::read_memory(&folder.0).unwrap());
        assert!(!menu.status().unwrap().memory);
        juling_engine::save_memory(&folder.0, true).unwrap();
        assert!(menu.status().unwrap().memory);
        std::fs::write(folder.file(), "?").unwrap();
        assert!(menu
            .change_memory(|dir| juling_engine::save_memory(dir, false))
            .is_err());
        assert_eq!(std::fs::read_to_string(folder.file()).unwrap(), "?");
    }

    #[test]
    fn memory_is_cleared_only_after_an_explicit_yes() {
        let folder = Folder::new("clear");
        let saved = "off\t3\nabcd\t中文\n";
        std::fs::write(folder.file(), saved).unwrap();
        std::fs::write(folder.0.join("phrases.txt"), "hi|測試|內容").unwrap();
        let menu = folder.menu();
        let read = || std::fs::read_to_string(folder.file()).unwrap();
        for (reply, text) in [
            (IDNO, None),
            (IDCANCEL, None),
            (MESSAGEBOX_RESULT(0), Some(CLEAR_UNASKED)),
        ] {
            ANSWER.set(reply);
            assert_eq!(menu.clear_memory(), text);
            assert_eq!(read(), saved);
        }
        let asked = ASKED.take();
        assert_eq!(asked.len(), 3);
        for (text, style) in asked {
            assert!(text.contains("話術庫和其他設定不會變動"));
            assert!(style.contains(MB_YESNO | MB_DEFBUTTON2));
        }
        ANSWER.set(IDYES);
        assert_eq!(menu.clear_memory(), None);
        assert_eq!(ASKED.take().len(), 1);
        assert_eq!(read(), "off\t4\n");
        let phrases = std::fs::read_to_string(folder.0.join("phrases.txt"));
        assert_eq!(phrases.unwrap(), "hi|測試|內容");
    }

    #[test]
    fn a_failed_clear_is_reported_and_dialogs_do_not_overlap() {
        let folder = Folder::new("failed");
        // 用資料夾佔住檔名，讓清除一定失敗。
        std::fs::create_dir(folder.file()).unwrap();
        let menu = folder.menu();
        ANSWER.set(IDYES);
        menu.tracking.set(true);
        assert_eq!(menu.clear_memory(), None);
        assert!(ASKED.take().is_empty());
        menu.tracking.set(false);
        assert_eq!(menu.clear_memory(), None);
        let asked = ASKED.take();
        assert_eq!(asked.len(), 2);
        assert!(asked[1].0.contains("沒有清除成功"));
        assert!(!menu.tracking.get());
    }

    #[test]
    fn menu_owner_keeps_focus_and_cleans_up_only_its_own_window() -> Result<()> {
        unsafe {
            let before = (GetFocus(), GetForegroundWindow());
            let fallback = Owner::new(HWND::default())?;
            let hwnd = fallback.hwnd;
            assert!(!IsWindowVisible(hwnd).as_bool());
            assert_eq!(GetFocus(), before.0);
            assert_ne!(GetForegroundWindow(), hwnd);

            drop(Owner::new(hwnd)?);
            assert!(IsWindow(Some(hwnd)).as_bool());
            drop(fallback);
            assert!(!IsWindow(Some(hwnd)).as_bool());
            Ok(())
        }
    }
}
