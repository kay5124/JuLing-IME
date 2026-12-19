//! 話術庫視窗：左邊挑話術，右邊直接改。
//!
//! 控制項會在 `SendMessageW` 期間同步回呼視窗程序，所以狀態全用 Cell／RefCell，
//! 借用必須在呼叫任何會送訊息的 Win32 函式之前結束。

mod layout;
mod paint;
#[cfg(test)]
mod tests;

use crate::library::{Entry, ImportPlan, Library};
use layout::Layout;
use paint::{dp, inset, measure, rgb, Canvas, Palette, Theme};
use std::{
    cell::{Cell, RefCell},
    ffi::{c_void, OsString},
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    rc::Rc,
    sync::atomic::{AtomicIsize, Ordering},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{LibraryLoader::*, Shutdown::*, Threading::*},
        UI::{
            Controls::{Dialogs::*, *},
            HiDpi::*,
            Input::KeyboardAndMouse::*,
            WindowsAndMessaging::*,
        },
    },
};

const CLASS: &str = concat!("JuLingPhraseLibrary-", env!("CARGO_PKG_VERSION"));
const NAME: PCWSTR = w!("句翎注音 · 話術庫");

const SEARCH_LABEL: i32 = 100;
const SEARCH: i32 = 101;
const CLEAR: i32 = 102;
const ADD: i32 = 103;
const LIST: i32 = 104;
const HEADING: i32 = 105;
const TITLE_LABEL: i32 = 106;
const TITLE: i32 = 107;
const TITLE_ERROR: i32 = 108;
const BODY_LABEL: i32 = 109;
const BODY: i32 = 110;
const BODY_ERROR: i32 = 111;
const CODE_LABEL: i32 = 112;
const CODE: i32 = 113;
const CODE_HINT: i32 = 114;
const STATUS: i32 = 115;
const RESET: i32 = 116;
const SAVE: i32 = 117;
const ASK_C: i32 = 118;
const ASK_B: i32 = 119;
const ASK_A: i32 = 120;
const COPY: i32 = 121;
const DELETE: i32 = 122;
const IMPORT: i32 = 123;
const FIRST: i32 = SEARCH_LABEL;
const LAST: i32 = IMPORT;

const EDITS: [i32; 4] = [SEARCH, TITLE, BODY, CODE];
const BUTTONS: [i32; 10] = [
    CLEAR, ADD, IMPORT, RESET, SAVE, ASK_C, ASK_B, ASK_A, COPY, DELETE,
];

type Outcome<T> = std::result::Result<T, String>;

/// 測試以記憶體內的假資料替換，避免碰到使用者真正的話術檔。
trait Store {
    fn entries(&self) -> &[Entry];
    fn suggest_code(&self) -> String;
    fn save(&mut self, index: Option<usize>, entry: Entry) -> Outcome<usize>;
    fn delete(&mut self, index: usize) -> Outcome<()>;
    /// 只計算新增與略過的筆數，確認後才由 `apply_import` 寫入。
    fn preview_import(&mut self, path: &Path) -> Outcome<(usize, usize)>;
    fn apply_import(&mut self) -> Outcome<()>;
}

struct Disk {
    library: Library,
    import: Option<ImportPlan>,
}

impl Store for Disk {
    fn entries(&self) -> &[Entry] {
        self.library.entries()
    }
    fn suggest_code(&self) -> String {
        self.library.suggest_code()
    }
    fn save(&mut self, index: Option<usize>, entry: Entry) -> Outcome<usize> {
        self.library.save(index, entry)
    }
    fn delete(&mut self, index: usize) -> Outcome<()> {
        self.library.delete(index)
    }
    fn preview_import(&mut self, path: &Path) -> Outcome<(usize, usize)> {
        self.import = None;
        let plan = self.library.preview_import(path)?;
        let counts = (plan.added, plan.skipped);
        self.import = Some(plan);
        Ok(counts)
    }
    fn apply_import(&mut self) -> Outcome<()> {
        match self.import.take() {
            Some(plan) => self.library.apply_import(plan),
            None => Err("請重新選擇檔案".into()),
        }
    }
}

type Opener = Box<dyn Fn() -> Outcome<Box<dyn Store>>>;
type Picker = Box<dyn Fn(HWND) -> Option<PathBuf>>;

/// 使用者想做、但得先處理未儲存內容的事。
#[derive(Clone, Copy, Debug, PartialEq)]
enum After {
    Select(usize),
    Add,
    Import,
    Copy,
    Reset,
    Close,
}

/// 右下角目前顯示的訊息。
#[derive(Clone, Debug, PartialEq)]
enum Bar {
    Idle,
    Done(String),
    Notice(String),
    Ask(After),
    Import { added: usize, skipped: usize },
    Delete,
    Failed(String),
    Broken(String),
}

impl Bar {
    /// 由右至左；第一個是主要動作。
    fn choices(&self) -> &'static [&'static str] {
        match self {
            Self::Idle | Self::Done(_) => &[],
            Self::Ask(After::Reset) => &["放棄", "繼續編輯"],
            Self::Ask(_) => &["儲存", "不儲存", "繼續編輯"],
            Self::Notice(_) => &["知道了"],
            Self::Import { .. } => &["全部加入", "取消"],
            Self::Delete => &["刪除", "取消"],
            Self::Failed(_) => &["知道了", "重新讀取"],
            Self::Broken(_) => &["再試一次", "關閉"],
        }
    }

    fn destructive(&self) -> bool {
        matches!(self, Self::Delete | Self::Ask(After::Reset))
    }
}

struct App {
    hwnd: Cell<HWND>,
    ready: Cell<bool>,
    opener: Opener,
    picker: Picker,
    store: RefCell<Option<Box<dyn Store>>>,
    theme: RefCell<Rc<Theme>>,
    /// 搜尋後看得到的話術，內容是未篩選清單的索引。
    view: RefCell<Vec<usize>>,
    /// `None` 表示正在寫一筆新的。
    current: Cell<Option<usize>>,
    last: Cell<usize>,
    baseline: RefCell<Entry>,
    bar: RefCell<Bar>,
    missing: Cell<(bool, bool)>,
    loading: Cell<bool>,
    keyboard: Cell<bool>,
    hot: Cell<HWND>,
    hot_row: Cell<i32>,
    focus: Cell<HWND>,
    scrollbar: Cell<bool>,
    layout: Cell<Layout>,
}

impl App {
    fn new(opener: Opener, picker: Picker) -> Self {
        Self {
            hwnd: Cell::default(),
            ready: Cell::new(false),
            opener,
            picker,
            store: RefCell::new(None),
            theme: RefCell::new(Rc::new(Theme::new(Palette::system(), 96))),
            view: RefCell::default(),
            current: Cell::new(None),
            last: Cell::new(0),
            baseline: RefCell::default(),
            bar: RefCell::new(Bar::Idle),
            missing: Cell::new((false, false)),
            loading: Cell::new(false),
            keyboard: Cell::new(false),
            hot: Cell::default(),
            hot_row: Cell::new(-1),
            focus: Cell::default(),
            scrollbar: Cell::new(true),
            layout: Cell::default(),
        }
    }

    /// 建立隱藏的視窗並載入話術；呼叫端決定何時顯示。`self` 在視窗存活期間不可移動。
    fn create(self: &Rc<Self>, at: POINT) -> Result<()> {
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None)?.into();
            let class_name = HSTRING::from(CLASS);
            let class = WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                hIcon: LoadIconW(Some(instance), PCWSTR(1 as _))
                    .or_else(|_| LoadIconW(None, IDI_APPLICATION))?,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: PCWSTR(class_name.as_ptr()),
                ..Default::default()
            };
            RegisterClassW(&class);
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                &class_name,
                NAME,
                WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                at.x,
                at.y,
                0,
                0,
                None,
                None,
                Some(instance),
                Some(Rc::as_ptr(self).cast()),
            )?;
            self.build(instance)?;
        }
        self.ready.set(true);
        self.restyle(Palette::system(), unsafe {
            GetDpiForWindow(self.hwnd.get()) as i32
        });
        self.start();
        Ok(())
    }

    /// 建立順序就是 Tab 順序，標籤緊接在欄位前讓螢幕閱讀器取得名稱。
    fn build(&self, instance: HINSTANCE) -> Result<()> {
        let button = BS_OWNERDRAW as u32 | WS_TABSTOP.0;
        let line = ES_AUTOHSCROLL as u32 | WS_TABSTOP.0;
        let text = (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32;
        let list = LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT;
        const NO_PREFIX: u32 = 0x80;
        let controls = [
            (SEARCH_LABEL, w!("STATIC"), "搜尋話術", NO_PREFIX),
            (SEARCH, w!("EDIT"), "", line),
            (CLEAR, w!("BUTTON"), "清除搜尋", button),
            (ADD, w!("BUTTON"), "新增話術", button),
            (IMPORT, w!("BUTTON"), "匯入", button),
            (
                LIST,
                w!("LISTBOX"),
                "話術清單",
                list as u32 | WS_VSCROLL.0 | WS_TABSTOP.0,
            ),
            (HEADING, w!("STATIC"), "", NO_PREFIX),
            (TITLE_LABEL, w!("STATIC"), "標題", NO_PREFIX),
            (TITLE, w!("EDIT"), "", line),
            (TITLE_ERROR, w!("STATIC"), "", NO_PREFIX),
            (BODY_LABEL, w!("STATIC"), "回覆內容", NO_PREFIX),
            (BODY, w!("EDIT"), "", text | WS_VSCROLL.0 | WS_TABSTOP.0),
            (BODY_ERROR, w!("STATIC"), "", NO_PREFIX),
            (CODE_LABEL, w!("STATIC"), "快捷代碼", NO_PREFIX),
            (CODE, w!("EDIT"), "", line),
            (CODE_HINT, w!("STATIC"), "", NO_PREFIX),
            (STATUS, w!("STATIC"), "", NO_PREFIX),
            (RESET, w!("BUTTON"), "", button),
            (SAVE, w!("BUTTON"), "儲存", button),
            (ASK_C, w!("BUTTON"), "", button),
            (ASK_B, w!("BUTTON"), "", button),
            (ASK_A, w!("BUTTON"), "", button),
            (COPY, w!("BUTTON"), "複製成新話術", button),
            (DELETE, w!("BUTTON"), "刪除", button),
        ];
        self.loading.set(true);
        for (id, class, text, style) in controls {
            unsafe {
                let hwnd = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    class,
                    &HSTRING::from(text),
                    WS_CHILD | WINDOW_STYLE(style),
                    0,
                    0,
                    0,
                    0,
                    Some(self.hwnd.get()),
                    Some(HMENU(id as usize as *mut c_void)),
                    Some(instance),
                    None,
                )?;
                if EDITS.contains(&id) {
                    send(hwnd, EM_SETLIMITTEXT, 0, 0);
                }
                if id == SEARCH {
                    let old = replace_long(hwnd, GWLP_WNDPROC, cue_proc as *const () as isize);
                    EDIT_PROC.store(old, Ordering::Relaxed);
                }
            }
        }
        self.loading.set(false);
        Ok(())
    }

    fn start(&self) {
        match (self.opener)() {
            Ok(store) => {
                let first = store
                    .entries()
                    .iter()
                    .position(|entry| entry.code.is_empty());
                *self.store.borrow_mut() = Some(store);
                self.filter();
                if self.count() == 0 {
                    self.draft(None);
                } else {
                    self.open(first.unwrap_or(0));
                    self.set_focus(if first.is_some() { TITLE } else { SEARCH });
                }
            }
            Err(error) => {
                *self.store.borrow_mut() = None;
                self.set_bar(Bar::Broken(error));
            }
        }
    }

    // ---- 資料 ----

    fn count(&self) -> usize {
        self.store
            .borrow()
            .as_ref()
            .map_or(0, |s| s.entries().len())
    }

    fn entry(&self, index: usize) -> Option<Entry> {
        let store = self.store.borrow();
        store.as_ref()?.entries().get(index).cloned()
    }

    fn repairing(&self) -> bool {
        self.current.get().is_some_and(|index| {
            self.store
                .borrow()
                .as_ref()
                .and_then(|store| store.entries().get(index))
                .is_some_and(|entry| entry.code.is_empty())
        })
    }

    fn values(&self) -> Entry {
        Entry {
            code: self.text(CODE),
            title: self.text(TITLE),
            text: lines_to_lf(&self.text(BODY)),
        }
    }

    fn dirty(&self) -> bool {
        self.store.borrow().is_some() && self.values() != *self.baseline.borrow()
    }

    fn fill(&self, entry: &Entry) {
        self.loading.set(true);
        self.set_text(TITLE, &entry.title);
        self.set_text(BODY, &lines_to_crlf(&entry.text));
        self.set_text(CODE, &entry.code);
        self.loading.set(false);
    }

    fn open(&self, index: usize) {
        let Some(mut entry) = self.entry(index) else {
            return;
        };
        if entry.code.is_empty() {
            if let Some(store) = self.store.borrow().as_ref() {
                entry.code = store.suggest_code();
            }
        }
        self.current.set(Some(index));
        self.last.set(index);
        self.fill(&entry);
        let shown = self.values();
        *self.baseline.borrow_mut() = shown;
        self.shown();
    }

    /// 開一筆空白或以既有內容起頭的草稿，代碼一律重新配。
    fn draft(&self, from: Option<Entry>) {
        let code = match self.store.borrow().as_ref() {
            Some(store) => store.suggest_code(),
            None => return,
        };
        let copied = from.is_some();
        let mut entry = from.unwrap_or_default();
        entry.code = code.clone();
        self.current.set(None);
        self.fill(&entry);
        *self.baseline.borrow_mut() = Entry {
            code,
            ..Entry::default()
        };
        self.shown();
        self.set_focus(TITLE);
        if copied {
            send(self.item(TITLE), EM_SETSEL, 0, -1);
        }
    }

    fn shown(&self) {
        self.missing.set((false, false));
        *self.bar.borrow_mut() = Bar::Idle;
        self.sync_selection();
        self.refresh();
        self.redraw();
    }

    fn save(&self) -> bool {
        if self.store.borrow().is_none() {
            return false;
        }
        let mut entry = self.values();
        let missing = (entry.title.trim().is_empty(), entry.text.trim().is_empty());
        self.missing.set(missing);
        if missing != (false, false) {
            self.set_bar(Bar::Idle);
            self.set_focus(if missing.0 { TITLE } else { BODY });
            return false;
        }
        let current = self.current.get();
        if current.is_none() || self.dirty() || self.repairing() {
            entry.title = entry.title.trim().to_owned();
            entry.code = entry.code.trim().to_owned();
            let result = match self.store.borrow_mut().as_mut() {
                Some(store) => store.save(current, entry),
                None => return false,
            };
            let index = match result {
                Ok(index) => index,
                Err(error) => {
                    self.set_bar(Bar::Failed(format!(
                        "沒有儲存成功：{error}\n你輸入的內容還在。"
                    )));
                    return false;
                }
            };
            self.current.set(Some(index));
            self.last.set(index);
            if let Some(saved) = self.entry(index) {
                self.fill(&saved);
            }
            let shown = self.values();
            *self.baseline.borrow_mut() = shown;
            self.filter();
            if !self.view.borrow().contains(&index) {
                self.clear_search();
            }
        }
        self.set_bar(Bar::Done("✓ 已儲存".into()));
        true
    }

    fn delete(&self) {
        let Some(index) = self.current.get() else {
            return;
        };
        let result = match self.store.borrow_mut().as_mut() {
            Some(store) => store.delete(index),
            None => return,
        };
        if let Err(error) = result {
            self.set_bar(Bar::Failed(format!("沒有刪除成功：{error}")));
            return;
        }
        self.filter();
        match self.count() {
            0 => self.draft(None),
            count => {
                self.open(index.min(count - 1));
                self.set_focus(if self.view.borrow().is_empty() {
                    SEARCH
                } else {
                    LIST
                });
            }
        }
        self.set_bar(Bar::Done("✓ 已刪除".into()));
    }

    /// 選檔期間會跑對話框自己的訊息迴圈，回來時視窗可能已經關了。
    fn import(&self) {
        let Some(path) = (self.picker)(self.hwnd.get()) else {
            return;
        };
        if self.hwnd.get().is_invalid() {
            return;
        }
        let counts = match self.store.borrow_mut().as_mut() {
            Some(store) => store.preview_import(&path),
            None => return,
        };
        self.set_bar(match counts {
            Err(error) => Bar::Notice(format!("這個檔案讀不進來：{error}")),
            Ok((0, 0)) => Bar::Notice("這個檔案裡沒有話術。".into()),
            Ok((0, skipped)) => Bar::Notice(format!(
                "沒有新的話術可以加入，{skipped} 則都是重複的。原有話術不會被改掉。"
            )),
            Ok((added, skipped)) => Bar::Import { added, skipped },
        });
    }

    fn apply_import(&self, added: usize) {
        let before = self.count();
        let current = self.current.get().and_then(|index| self.entry(index));
        let result = match self.store.borrow_mut().as_mut() {
            Some(store) => store.apply_import(),
            None => return,
        };
        if let Err(error) = result {
            self.set_bar(Bar::Failed(format!(
                "沒有匯入成功：{error}\n原有話術不會被改掉。"
            )));
            return;
        }
        let same = current.and_then(|entry| self.position(&entry));
        self.clear_search();
        if self.count() > 0 {
            self.open(same.unwrap_or(before.min(self.count() - 1)));
        }
        self.set_bar(Bar::Done(format!("✓ 已加入 {added} 則")));
        self.set_focus(LIST);
    }

    fn position(&self, entry: &Entry) -> Option<usize> {
        let store = self.store.borrow();
        store.as_ref()?.entries().iter().position(|e| e == entry)
    }

    /// 話術檔被別處改過時重新讀取；畫面上未儲存的內容保留。
    fn reload(&self) {
        let dirty = self.dirty();
        let before = self.current.get().and_then(|index| self.entry(index));
        let store = match (self.opener)() {
            Ok(store) => store,
            Err(error) => {
                self.set_bar(Bar::Failed(format!(
                    "沒有讀取成功：{error}\n你輸入的內容還在。"
                )));
                return;
            }
        };
        let same = before.and_then(|old| store.entries().iter().position(|e| *e == old));
        let code = self.text(CODE);
        let taken = store.entries().iter().any(|e| e.code == code);
        let fresh = store.suggest_code();
        *self.store.borrow_mut() = Some(store);
        if !dirty {
            self.filter();
            match self.count() {
                0 => self.draft(None),
                count => self.open(same.unwrap_or(self.last.get()).min(count - 1)),
            }
            self.set_bar(Bar::Done("✓ 已重新讀取".into()));
            self.set_focus(LIST);
            return;
        }
        self.current.set(same);
        if same.is_none() {
            if taken {
                self.loading.set(true);
                self.set_text(CODE, &fresh);
                self.loading.set(false);
            }
            *self.baseline.borrow_mut() = Entry {
                code: fresh,
                ..Entry::default()
            };
        }
        self.filter();
        self.set_bar(Bar::Done("請再按一次儲存".into()));
        self.set_focus(SAVE);
    }

    // ---- 動作 ----

    fn request(&self, after: After) {
        if self.dirty() {
            self.set_bar(Bar::Ask(after));
        } else {
            self.apply(after);
        }
    }

    fn apply(&self, after: After) {
        match after {
            After::Select(index) => self.open(index),
            After::Add => self.draft(None),
            After::Import => {
                if self.dirty() {
                    self.apply(After::Reset);
                }
                self.set_bar(Bar::Idle);
                self.import();
            }
            After::Copy => {
                if let Some(mut entry) = self.current.get().and_then(|i| self.entry(i)) {
                    entry.title.push_str("（複製）");
                    self.draft(Some(entry));
                }
            }
            After::Reset => match self.count() {
                0 => self.draft(None),
                count => {
                    let index = self.current.get().unwrap_or(self.last.get());
                    self.open(index.min(count - 1));
                    self.set_focus(TITLE);
                }
            },
            After::Close => unsafe {
                let _ = DestroyWindow(self.hwnd.get());
            },
        }
    }

    fn answer(&self, choice: i32) {
        let bar = self.bar.borrow().clone();
        match (bar, choice) {
            (Bar::Ask(After::Reset), ASK_A) => self.apply(After::Reset),
            (Bar::Ask(after), ASK_A) if after != After::Reset => {
                let target = match after {
                    After::Select(index) => self.entry(index),
                    _ => None,
                };
                if !self.save() {
                    return;
                }
                let moved = target.and_then(|entry| self.position(&entry));
                self.apply(moved.map_or(after, After::Select));
                if matches!(after, After::Select(_) | After::Add | After::Copy) {
                    self.set_bar(Bar::Done("✓ 已儲存".into()));
                }
            }
            (Bar::Import { added, .. }, ASK_A) => self.apply_import(added),
            (Bar::Ask(after), ASK_B) if after != After::Reset => self.apply(after),
            (Bar::Delete, ASK_A) => self.delete(),
            (Bar::Failed(_), ASK_B) => self.reload(),
            (Bar::Broken(_), ASK_A) => self.start(),
            (Bar::Broken(_), _) => self.apply(After::Close),
            _ => {
                self.set_bar(Bar::Idle);
                self.set_focus(BODY);
            }
        }
    }

    fn command(&self, id: i32, notice: u32) {
        if self.loading.get() {
            return;
        }
        match (id, notice) {
            (SEARCH, EN_CHANGE) => {
                self.filter();
                self.refresh();
            }
            (TITLE | BODY | CODE, EN_CHANGE) => self.typed(id),
            (_, EN_SETFOCUS | EN_KILLFOCUS) if EDITS.contains(&id) => self.redraw_frames(),
            (LIST, LBN_SELCHANGE) => self.picked(),
            (CLEAR, BN_CLICKED) => {
                self.clear_search();
                self.refresh();
                self.set_focus(SEARCH);
            }
            (ADD, BN_CLICKED) => {
                if self.current.get().is_none() && !self.dirty() {
                    self.set_focus(TITLE);
                } else {
                    self.request(After::Add);
                }
            }
            (IMPORT, BN_CLICKED) => self.request(After::Import),
            (COPY, BN_CLICKED) => self.request(After::Copy),
            (RESET, BN_CLICKED) => self.request(After::Reset),
            (DELETE, BN_CLICKED) => self.set_bar(Bar::Delete),
            (SAVE, BN_CLICKED) => {
                self.save();
            }
            (ASK_A | ASK_B | ASK_C, BN_CLICKED) => self.answer(id),
            _ => {}
        }
    }

    fn typed(&self, id: i32) {
        let (title, body) = self.missing.get();
        let missing = (title && id != TITLE, body && id != BODY);
        let idle = *self.bar.borrow() == Bar::Idle;
        if missing != (title, body) || !idle {
            self.missing.set(missing);
            self.set_bar(Bar::Idle);
        } else {
            self.refresh();
        }
    }

    fn picked(&self) {
        let row = send(self.item(LIST), LB_GETCURSEL, 0, 0);
        let index = self.view.borrow().get(row as usize).copied();
        if let Some(index) = index {
            if self.current.get() != Some(index) {
                self.request(After::Select(index));
            }
        }
        self.sync_selection();
    }

    /// 回傳 true 表示已處理，不再交給控制項。
    fn key(&self, key: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        let focus = unsafe { GetFocus() };
        let id = unsafe { GetDlgCtrlID(focus) };
        if ctrl {
            match key {
                VK_A if EDITS.contains(&id) => {
                    send(focus, EM_SETSEL, 0, -1);
                }
                VK_S if self.store.borrow().is_some() => {
                    self.save();
                }
                VK_N if self.store.borrow().is_some() => self.command(ADD, BN_CLICKED),
                VK_F if self.store.borrow().is_some() => {
                    self.set_focus(SEARCH);
                    send(self.item(SEARCH), EM_SETSEL, 0, -1);
                }
                _ => return false,
            }
            return true;
        }
        match key {
            VK_TAB => unsafe {
                self.keyboard.set(true);
                let from = (!focus.is_invalid()).then_some(focus);
                if let Ok(next) = GetNextDlgTabItem(self.hwnd.get(), from, shift) {
                    let _ = SetFocus(Some(next));
                    if [SEARCH, TITLE, CODE].contains(&GetDlgCtrlID(next)) {
                        send(next, EM_SETSEL, 0, -1);
                    }
                }
            },
            VK_ESCAPE => {
                let bar = self.bar.borrow().clone();
                if !matches!(bar, Bar::Broken(_)) && !bar.choices().is_empty() {
                    self.set_bar(Bar::Idle);
                    self.set_focus(BODY);
                } else if id == SEARCH {
                    self.command(CLEAR, BN_CLICKED);
                }
            }
            VK_RETURN if BUTTONS.contains(&id) => {
                send(focus, BM_CLICK, 0, 0);
            }
            VK_RETURN if id == TITLE || id == LIST => self.set_focus(BODY),
            VK_RETURN if id == CODE => {
                self.save();
            }
            VK_RETURN if id == SEARCH => {
                let first = self.view.borrow().first().copied();
                if let Some(index) = first {
                    if self.current.get() != Some(index) {
                        self.request(After::Select(index));
                    }
                    if self.bar.borrow().choices().is_empty() {
                        self.set_focus(BODY);
                    }
                }
            }
            VK_DOWN if id == SEARCH && self.visible(LIST) => self.set_focus(LIST),
            VK_DELETE if id == LIST && self.current.get().is_some() => self.set_bar(Bar::Delete),
            _ => {
                self.keyboard.set(true);
                return false;
            }
        }
        true
    }

    fn close(&self) {
        if self.dirty() {
            unsafe {
                if IsIconic(self.hwnd.get()).as_bool() {
                    let _ = ShowWindow(self.hwnd.get(), SW_RESTORE);
                }
            }
        }
        self.request(After::Close);
    }

    // ---- 清單 ----

    fn filter(&self) {
        let query = self.text(SEARCH).to_lowercase();
        let rows: Vec<(usize, String)> = match self.store.borrow().as_ref() {
            Some(store) => store
                .entries()
                .iter()
                .enumerate()
                .filter(|(_, entry)| matches(entry, &query))
                .map(|(index, entry)| {
                    let status = if entry.code.is_empty() {
                        "待修正，"
                    } else {
                        ""
                    };
                    (
                        index,
                        format!("{status}{}，{}", entry.title, preview(&entry.text)),
                    )
                })
                .collect(),
            None => Vec::new(),
        };
        let list = self.item(LIST);
        *self.view.borrow_mut() = rows.iter().map(|row| row.0).collect();
        send(list, WM_SETREDRAW, 0, 0);
        send(list, LB_RESETCONTENT, 0, 0);
        for (_, label) in &rows {
            let label = HSTRING::from(label);
            send(list, LB_ADDSTRING, 0, label.as_ptr() as isize);
        }
        send(list, WM_SETREDRAW, 1, 0);
        self.hot_row.set(-1);
        self.sync_selection();
        self.relayout(true);
        self.redraw();
    }

    fn clear_search(&self) {
        self.loading.set(true);
        self.set_text(SEARCH, "");
        self.loading.set(false);
        self.filter();
    }

    fn sync_selection(&self) {
        let current = self.current.get();
        let row = self
            .view
            .borrow()
            .iter()
            .position(|&index| Some(index) == current)
            .map_or(-1, |row| row as isize);
        let list = self.item(LIST);
        if send(list, LB_GETCURSEL, 0, 0) != row {
            send(list, LB_SETCURSEL, row as usize, 0);
        }
    }

    // ---- 畫面 ----

    fn set_bar(&self, bar: Bar) {
        let focus = match &bar {
            Bar::Delete => Some(ASK_B),
            bar if !bar.choices().is_empty() => Some(ASK_A),
            _ => None,
        };
        *self.bar.borrow_mut() = bar;
        self.refresh();
        self.redraw();
        if let Some(id) = focus {
            self.set_focus(id);
        }
    }

    fn message(&self) -> String {
        let title = || {
            let text = self.text(TITLE);
            match text.trim() {
                "" => "這筆話術".to_owned(),
                text => format!("「{}」", clip(text, 18)),
            }
        };
        match &*self.bar.borrow() {
            Bar::Idle if self.repairing() => "儲存前會自動備份".into(),
            Bar::Idle if self.dirty() => "還沒儲存".into(),
            Bar::Idle => String::new(),
            Bar::Done(text) | Bar::Notice(text) => text.clone(),
            Bar::Import { added, skipped } => {
                format!("新增 {added} 則、略過重複 {skipped} 則，原有話術不會被改掉。")
            }
            Bar::Ask(After::Reset) => "要放棄剛才輸入的內容嗎？".into(),
            Bar::Ask(_) => format!("{}還沒儲存，要先儲存嗎？", title()),
            Bar::Delete => format!("要刪除{}嗎？刪除後無法復原。", title()),
            Bar::Failed(error) => error.clone(),
            Bar::Broken(error) => format!("{error}\n原本的話術沒有被更動。"),
        }
    }

    /// 依目前狀態更新文字與按鈕。
    fn refresh(&self) {
        if !self.ready.get() {
            return;
        }
        let draft = self.current.get().is_none();
        let broken = matches!(*self.bar.borrow(), Bar::Broken(_));
        let missing = self.missing.get();
        let choices = self.bar.borrow().choices();
        self.set_text(
            HEADING,
            match (broken, draft) {
                (true, _) => "打不開話術庫",
                (_, true) => "新增話術",
                _ if self.repairing() => "待修正",
                _ => "修改話術",
            },
        );
        self.set_text(TITLE_ERROR, if missing.0 { "請填標題" } else { "" });
        self.set_text(BODY_ERROR, if missing.1 { "請填回覆內容" } else { "" });
        self.set_text(
            CODE_HINT,
            if draft || self.repairing() {
                "已自動填好"
            } else {
                "叫出話術時輸入"
            },
        );
        self.set_text(
            RESET,
            if draft {
                "取消新增"
            } else {
                "取消修改"
            },
        );
        for (id, text) in [ASK_A, ASK_B, ASK_C].into_iter().zip(choices) {
            self.set_text(id, text);
        }
        self.set_text(STATUS, &self.message());
        self.relayout(false);
        self.fit_scrollbar();
    }

    fn relayout(&self, force: bool) {
        if !self.ready.get() {
            return;
        }
        let theme = self.theme();
        let mut client = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd.get(), &mut client);
        }
        let bar = self.bar.borrow().clone();
        let layout = Layout::new(
            &theme,
            client,
            &layout::Content {
                broken: matches!(bar, Bar::Broken(_)),
                draft: self.current.get().is_none(),
                resettable: self.dirty() || self.current.get().is_none() && self.count() > 0,
                rows: !self.view.borrow().is_empty(),
                searching: !self.text(SEARCH).is_empty(),
                message: self.message(),
                choices: bar.choices(),
            },
        );
        if !force && layout == self.layout.get() {
            return;
        }
        self.layout.set(layout);
        let focus = unsafe { GetFocus() };
        for (id, area) in layout.controls() {
            let flags = SWP_NOZORDER
                | SWP_NOACTIVATE
                | if area.is_some() {
                    SWP_SHOWWINDOW
                } else {
                    SWP_HIDEWINDOW | SWP_NOMOVE | SWP_NOSIZE
                };
            let area = area.unwrap_or_default();
            unsafe {
                let _ = SetWindowPos(
                    self.item(id),
                    None,
                    area.left,
                    area.top,
                    area.right - area.left,
                    area.bottom - area.top,
                    flags,
                );
            }
        }
        let lost = layout
            .controls()
            .iter()
            .any(|(id, area)| area.is_none() && self.item(*id) == focus);
        if lost {
            self.set_focus(TITLE);
        }
        self.redraw();
    }

    /// EDIT 的捲軸預設永遠佔位；內容放得下時收起來。
    fn fit_scrollbar(&self) {
        let body = self.item(BODY);
        let mut area = RECT::default();
        send(body, EM_GETRECT, 0, &raw mut area as isize);
        let line = measure(&self.theme().input, "字", 0).cy.max(1);
        let needed = send(body, EM_GETLINECOUNT, 0, 0) as i32 > (area.bottom - area.top) / line;
        if needed != self.scrollbar.replace(needed) {
            unsafe {
                let _ = ShowScrollBar(body, SB_VERT, needed);
            }
        }
    }

    fn restyle(&self, palette: Palette, dpi: i32) {
        let theme = Rc::new(Theme::new(palette, dpi));
        for id in FIRST..=LAST {
            let font = match id {
                HEADING => &theme.heading,
                TITLE_LABEL | BODY_LABEL => &theme.strong,
                SEARCH | TITLE | BODY | CODE => &theme.input,
                CODE_LABEL | CODE_HINT => &theme.small,
                _ => &theme.body,
            };
            send(self.item(id), WM_SETFONT, font.0 .0 as usize, 0);
        }
        send(self.item(LIST), LB_SETITEMHEIGHT, 0, dp(68, dpi) as isize);
        let scroll = if palette.dark {
            w!("DarkMode_Explorer")
        } else {
            w!("Explorer")
        };
        let dark = BOOL::from(palette.dark);
        unsafe {
            for id in [LIST, BODY] {
                let _ = SetWindowTheme(self.item(id), scroll, None);
            }
            let _ = DwmSetWindowAttribute(
                self.hwnd.get(),
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&raw const dark).cast(),
                size_of::<BOOL>() as u32,
            );
        }
        // 換下的字型要等控制項都改用新字型後才能釋放。
        let old = self.theme.replace(theme);
        self.scrollbar.set(true);
        unsafe {
            let _ = ShowScrollBar(self.item(BODY), SB_VERT, true);
        }
        self.relayout(true);
        self.fit_scrollbar();
        drop(old);
    }

    fn theme(&self) -> Rc<Theme> {
        self.theme.borrow().clone()
    }

    fn foot_color(&self) -> u32 {
        let palette = self.theme().palette;
        match &*self.bar.borrow() {
            Bar::Ask(_) | Bar::Notice(_) | Bar::Import { .. } => palette.ask,
            Bar::Delete | Bar::Failed(_) => palette.alert,
            _ => palette.back,
        }
    }

    fn redraw(&self) {
        unsafe {
            let _ = RedrawWindow(
                Some(self.hwnd.get()),
                None,
                None,
                RDW_INVALIDATE | RDW_ALLCHILDREN,
            );
        }
    }

    fn redraw_frames(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd.get()), None, false);
        }
    }

    fn paint(&self, dc: HDC) {
        let theme = self.theme();
        let (p, layout) = (theme.palette, self.layout.get());
        let d = |v| dp(v, theme.dpi);
        let client = layout.client;
        let Some(mut canvas) = Canvas::new(client.right, client.bottom) else {
            return;
        };
        canvas.fill(client, p.back);
        canvas.fill(layout.pane, p.pane);
        canvas.fill(
            RECT {
                left: layout.pane.right - d(1),
                ..layout.pane
            },
            p.border,
        );
        let broken = matches!(*self.bar.borrow(), Bar::Broken(_));
        if !broken {
            let focus = unsafe { GetFocus() };
            let missing = self.missing.get();
            for (id, area, error) in [
                (SEARCH, layout.search_frame, false),
                (TITLE, layout.title_frame, missing.0),
                (BODY, layout.body_frame, missing.1),
                (CODE, layout.code_frame, false),
            ] {
                self.frame(&mut canvas, &theme, area, self.item(id) == focus, error);
            }
            let icon = RECT {
                right: layout.search_frame.left + d(42),
                ..layout.search_frame
            };
            let center = DT_CENTER | DT_VCENTER | DT_SINGLELINE;
            canvas.text(&theme.icon, p.muted, "\u{e721}", icon, center);
            canvas.fill(layout.foot, self.foot_color());
            if self.view.borrow().is_empty() {
                let text = if self.count() == 0 {
                    "還沒有話術。\n在右邊填好標題和回覆內容，按「儲存」就會出現在這裡。".to_owned()
                } else {
                    format!(
                        "找不到「{}」\n換個詞試試看。",
                        clip(self.text(SEARCH).trim(), 12)
                    )
                };
                let area = inset(layout.list, d(12));
                canvas.text(&theme.body, p.muted, &text, area, DT_WORDBREAK);
            }
        }
        canvas.blit(dc, 0, 0);
    }

    fn frame(&self, canvas: &mut Canvas, theme: &Theme, area: RECT, focus: bool, error: bool) {
        let p = theme.palette;
        let (line, radius) = (dp(1, theme.dpi), dp(6, theme.dpi));
        let (side, under, weight) = match (error, focus) {
            (true, _) => (p.danger, p.danger, dp(2, theme.dpi)),
            (_, true) => (p.border, p.accent, dp(2, theme.dpi)),
            _ => (p.border, p.edge, line),
        };
        canvas.round(area, radius, under);
        let upper = RECT {
            bottom: area.bottom - weight,
            ..area
        };
        canvas.round(upper, radius, side);
        let inner = RECT {
            bottom: area.bottom - weight,
            ..inset(area, line)
        };
        canvas.round(inner, radius - line, p.field);
    }

    fn draw_button(&self, item: &DRAWITEMSTRUCT) {
        let theme = self.theme();
        let p = theme.palette;
        let d = |v| dp(v, theme.dpi);
        let id = item.CtlID as i32;
        let area = RECT {
            right: item.rcItem.right - item.rcItem.left,
            bottom: item.rcItem.bottom - item.rcItem.top,
            ..Default::default()
        };
        let Some(mut canvas) = Canvas::new(area.right, area.bottom) else {
            return;
        };
        let pressed = has(item, ODS_SELECTED);
        let hot = pressed || self.hot.get() == item.hwndItem;
        let under = match id {
            ADD | IMPORT => p.pane,
            CLEAR => p.field,
            COPY | DELETE => p.back,
            _ => self.foot_color(),
        };
        let quiet = if hot { p.row_hot } else { under };
        let (fill, ink, border) = match id {
            ASK_A if self.bar.borrow().destructive() => (p.danger, p.back, p.danger),
            SAVE | ASK_A if hot => (p.fill_hot, p.on_fill, p.fill_hot),
            SAVE | ASK_A => (p.fill, p.on_fill, p.fill),
            COPY => (quiet, p.text, quiet),
            CLEAR => (quiet, p.muted, quiet),
            DELETE => (quiet, p.danger, quiet),
            _ if hot => (p.row_hot, p.text, p.edge),
            _ => (p.field, p.text, p.edge),
        };
        canvas.fill(area, under);
        canvas.outline(area, d(6), d(1), border, fill);
        if has(item, ODS_FOCUS) && self.keyboard.get() {
            canvas.outline(inset(area, d(3)), d(4), d(2), ink, fill);
        }
        let center = DT_CENTER | DT_VCENTER | DT_SINGLELINE;
        let text = self.text(id);
        match id {
            CLEAR => canvas.text(&theme.icon, ink, "\u{e711}", area, center),
            ADD => {
                let (icon, gap) = (d(16), d(8));
                let width = measure(&theme.body, &text, 0).cx;
                let left = (area.right - icon - gap - width) / 2;
                let icon_area = RECT {
                    left,
                    right: left + icon,
                    ..area
                };
                canvas.text(&theme.icon, p.accent, "\u{e710}", icon_area, center);
                let text_area = RECT {
                    left: left + icon + gap,
                    ..area
                };
                canvas.text(
                    &theme.body,
                    ink,
                    &text,
                    text_area,
                    DT_VCENTER | DT_SINGLELINE,
                );
            }
            SAVE | ASK_A => canvas.text(&theme.strong, ink, &text, area, center),
            _ => canvas.text(&theme.body, ink, &text, area, center),
        }
        canvas.blit(item.hDC, item.rcItem.left, item.rcItem.top);
    }

    fn draw_row(&self, item: &DRAWITEMSTRUCT) {
        let row = item.itemID as usize;
        let index = self.view.borrow().get(row).copied();
        let Some(entry) = index.and_then(|index| self.entry(index)) else {
            return;
        };
        let theme = self.theme();
        let p = theme.palette;
        let d = |v| dp(v, theme.dpi);
        let area = RECT {
            right: item.rcItem.right - item.rcItem.left,
            bottom: item.rcItem.bottom - item.rcItem.top,
            ..Default::default()
        };
        let Some(mut canvas) = Canvas::new(area.right, area.bottom) else {
            return;
        };
        let selected = has(item, ODS_SELECTED);
        let (fill, ink, muted) = if selected {
            (p.row, p.on_row, p.on_row_muted)
        } else if self.hot_row.get() == row as i32 {
            (p.row_hot, p.text, p.muted)
        } else {
            (p.pane, p.text, p.muted)
        };
        let card = RECT {
            top: d(2),
            bottom: area.bottom - d(2),
            ..area
        };
        canvas.fill(area, p.pane);
        canvas.round(card, d(8), fill);
        if has(item, ODS_FOCUS) && self.keyboard.get() {
            canvas.outline(card, d(8), d(2), ink, fill);
        }
        let line = DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS;
        let label = code_label(&entry);
        let code_width = measure(&theme.small, label, 0).cx.min(d(88));
        let right = area.right - d(14);
        let title = RECT {
            left: d(14),
            top: d(9),
            right: right - code_width - d(10),
            bottom: d(35),
        };
        let code = RECT {
            left: right - code_width,
            right,
            ..title
        };
        let body = RECT {
            top: d(35),
            right,
            bottom: d(59),
            ..title
        };
        let name = if entry.title.is_empty() {
            "請填標題"
        } else {
            &entry.title
        };
        canvas.text(&theme.strong, ink, name, title, line);
        canvas.text(&theme.small, muted, label, code, line);
        canvas.text(&theme.small, muted, &preview(&entry.text), body, line);
        canvas.blit(item.hDC, item.rcItem.left, item.rcItem.top);
    }

    /// WM_CTLCOLOR*：回傳底色筆刷並設定文字顏色。
    fn color(&self, dc: HDC, control: HWND) -> LRESULT {
        let p = self.theme().palette;
        let (text, back) = match unsafe { GetDlgCtrlID(control) } {
            LIST => (p.text, p.pane),
            SEARCH | TITLE | BODY | CODE => (p.text, p.field),
            TITLE_ERROR | BODY_ERROR => (p.danger, p.back),
            CODE_LABEL | CODE_HINT => (p.muted, p.back),
            STATUS => (
                match &*self.bar.borrow() {
                    Bar::Done(_) => p.ok,
                    Bar::Idle => p.muted,
                    _ => p.text,
                },
                self.foot_color(),
            ),
            _ => (p.text, p.back),
        };
        unsafe {
            SetTextColor(dc, rgb(text));
            SetBkColor(dc, rgb(back));
            SetDCBrushColor(dc, rgb(back));
            LRESULT(GetStockObject(DC_BRUSH).0 as isize)
        }
    }

    // ---- 控制項小工具 ----

    fn item(&self, id: i32) -> HWND {
        unsafe { GetDlgItem(Some(self.hwnd.get()), id) }.unwrap_or_default()
    }

    /// 視窗本身可能還沒顯示，所以只看控制項自己的樣式。
    fn visible(&self, id: i32) -> bool {
        unsafe { GetWindowLongPtrW(self.item(id), GWL_STYLE) as u32 & WS_VISIBLE.0 != 0 }
    }

    fn set_focus(&self, id: i32) {
        let target = self.item(if self.visible(id) { id } else { ASK_A });
        self.focus.set(target);
        unsafe {
            let _ = SetFocus(Some(target));
        }
    }

    fn text(&self, id: i32) -> String {
        text_of(self.item(id))
    }

    fn set_text(&self, id: i32, text: &str) {
        if self.text(id) != text {
            unsafe {
                let _ = SetWindowTextW(self.item(id), &HSTRING::from(text));
            }
        }
    }

    // ---- 訊息 ----

    /// 派送前先攔快捷鍵、Tab 與滑鼠移入移出。
    fn before(&self, msg: &MSG) -> bool {
        let window = self.hwnd.get();
        if msg.hwnd != window && !unsafe { IsChild(window, msg.hwnd) }.as_bool() {
            return false;
        }
        match msg.message {
            WM_KEYDOWN => {
                let down = |key: VIRTUAL_KEY| unsafe { GetKeyState(key.0 as i32) < 0 };
                return !down(VK_MENU)
                    && self.key(
                        VIRTUAL_KEY(msg.wParam.0 as u16),
                        down(VK_CONTROL),
                        down(VK_SHIFT),
                    );
            }
            // EDIT 會把 Ctrl+Backspace 當成可見的控制字元插入。
            WM_CHAR if msg.wParam.0 == 0x7f => return true,
            WM_LBUTTONDOWN => self.keyboard.set(false),
            WM_MOUSEMOVE => self.hover(msg.hwnd, msg.lParam),
            WM_MOUSELEAVE => self.hover(HWND::default(), LPARAM(0)),
            _ => {}
        }
        false
    }

    /// 用滑鼠點清單後直接把游標放進內容，少點一次。
    fn after(&self, msg: &MSG) {
        if msg.message == WM_LBUTTONUP
            && !self.hwnd.get().is_invalid()
            && msg.hwnd == self.item(LIST)
            && self.current.get().is_some()
            && self.bar.borrow().choices().is_empty()
        {
            self.set_focus(BODY);
        }
    }

    fn hover(&self, hwnd: HWND, at: LPARAM) {
        let list = self.item(LIST);
        let row = if hwnd == list {
            let hit = send(list, LB_ITEMFROMPOINT, 0, at.0);
            if hit >> 16 & 1 == 0 {
                (hit & 0xffff) as i32
            } else {
                -1
            }
        } else {
            -1
        };
        let old_row = self.hot_row.replace(row);
        let old = self.hot.replace(hwnd);
        unsafe {
            if old != hwnd {
                for each in [old, hwnd] {
                    if !each.is_invalid() && BUTTONS.contains(&GetDlgCtrlID(each)) {
                        let _ = InvalidateRect(Some(each), None, false);
                    }
                }
                if !hwnd.is_invalid() {
                    let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    });
                }
            }
            if old_row != row {
                for each in [old_row, row] {
                    let mut area = RECT::default();
                    if each >= 0
                        && send(list, LB_GETITEMRECT, each as usize, &raw mut area as isize) >= 0
                    {
                        let _ = InvalidateRect(Some(list), Some(&area), false);
                    }
                }
            }
        }
    }

    fn message_proc(&self, hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe {
            match msg {
                WM_COMMAND => self.command((w.0 & 0xffff) as i32, (w.0 >> 16 & 0xffff) as u32),
                WM_DRAWITEM => {
                    let item = &*(l.0 as *const DRAWITEMSTRUCT);
                    if item.CtlID as i32 == LIST {
                        self.draw_row(item);
                    } else {
                        self.draw_button(item);
                    }
                    return LRESULT(1);
                }
                WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC | WM_CTLCOLORLISTBOX => {
                    return self.color(HDC(w.0 as *mut c_void), HWND(l.0 as *mut c_void));
                }
                WM_ERASEBKGND => return LRESULT(1),
                WM_PAINT => {
                    let mut info = PAINTSTRUCT::default();
                    let dc = BeginPaint(hwnd, &mut info);
                    self.paint(dc);
                    let _ = EndPaint(hwnd, &info);
                }
                WM_PRINTCLIENT => self.paint(HDC(w.0 as *mut c_void)),
                WM_SIZE => {
                    if w.0 as u32 != SIZE_MINIMIZED {
                        self.relayout(false);
                        self.fit_scrollbar();
                    }
                }
                WM_GETMINMAXINFO => {
                    let info = &mut *(l.0 as *mut MINMAXINFO);
                    let work = work_area(hwnd);
                    let size = outer_size(760, 580, GetDpiForWindow(hwnd));
                    info.ptMinTrackSize = POINT {
                        x: size.cx.min(work.right - work.left),
                        y: size.cy.min(work.bottom - work.top),
                    };
                }
                WM_DPICHANGED => {
                    let area = &*(l.0 as *const RECT);
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        area.left,
                        area.top,
                        area.right - area.left,
                        area.bottom - area.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    let palette = self.theme().palette;
                    self.restyle(palette, (w.0 & 0xffff) as i32);
                }
                WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
                    let (theme, palette) = (self.theme(), Palette::system());
                    if theme.palette != palette {
                        self.restyle(palette, theme.dpi);
                    }
                }
                WM_LBUTTONDOWN => {
                    if let Some(id) = self.layout.get().field_at(point(l)) {
                        self.set_focus(id);
                    }
                }
                WM_SETCURSOR if (l.0 & 0xffff) as u32 == HTCLIENT && w.0 == hwnd.0 as usize => {
                    let mut at = POINT::default();
                    let _ = GetCursorPos(&mut at);
                    let _ = ScreenToClient(hwnd, &mut at);
                    if self.layout.get().field_at(at).is_some() {
                        SetCursor(LoadCursorW(None, IDC_IBEAM).ok());
                        return LRESULT(1);
                    }
                    return DefWindowProcW(hwnd, msg, w, l);
                }
                WM_ACTIVATE if w.0 & 0xffff == 0 => {
                    let focus = GetFocus();
                    if IsChild(hwnd, focus).as_bool() {
                        self.focus.set(focus);
                    }
                }
                WM_SETFOCUS => {
                    let id = GetDlgCtrlID(self.focus.get());
                    self.set_focus(if self.visible(id) { id } else { TITLE });
                }
                WM_CLOSE => self.close(),
                WM_QUERYENDSESSION => {
                    if !self.dirty() {
                        return LRESULT(1);
                    }
                    let _ = ShutdownBlockReasonCreate(hwnd, w!("有一筆話術還沒儲存"));
                    self.close();
                    return LRESULT(0);
                }
                WM_ENDSESSION => {
                    if w.0 != 0 {
                        self.apply(After::Close);
                    } else {
                        let _ = ShutdownBlockReasonDestroy(hwnd);
                    }
                }
                WM_DESTROY => PostQuitMessage(0),
                WM_NCDESTROY => {
                    replace_long(hwnd, GWLP_USERDATA, 0);
                    self.ready.set(false);
                    self.hwnd.set(HWND::default());
                }
                _ => return DefWindowProcW(hwnd, msg, w, l),
            }
        }
        LRESULT(0)
    }
}

impl Drop for App {
    fn drop(&mut self) {
        if !self.hwnd.get().is_invalid() {
            unsafe {
                let _ = DestroyWindow(self.hwnd.get());
            }
        }
    }
}

extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_NCCREATE {
            let create = &*(l.0 as *const CREATESTRUCTW);
            replace_long(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
            (*(create.lpCreateParams as *const App)).hwnd.set(hwnd);
        }
        match (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const App).as_ref() {
            Some(app) if app.ready.get() || msg == WM_NCDESTROY => {
                app.message_proc(hwnd, msg, w, l)
            }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
}

static EDIT_PROC: AtomicIsize = AtomicIsize::new(0);

/// 沒有 comctl32 v6 就沒有 EM_SETCUEBANNER，搜尋框的提示自己畫。
extern "system" fn cue_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let original: WNDPROC = std::mem::transmute(EDIT_PROC.load(Ordering::Relaxed));
        let result = CallWindowProcW(original, hwnd, msg, w, l);
        if matches!(msg, WM_PAINT | WM_PRINTCLIENT) && GetWindowTextLengthW(hwnd) == 0 {
            let parent = GetParent(hwnd).unwrap_or_default();
            let app = (GetWindowLongPtrW(parent, GWLP_USERDATA) as *const App).as_ref();
            if let Some(app) = app {
                let theme = app.theme();
                let mut area = RECT::default();
                let _ = GetClientRect(hwnd, &mut area);
                let _ = HideCaret(Some(hwnd));
                let dc = if msg == WM_PAINT {
                    GetDC(Some(hwnd))
                } else {
                    HDC(w.0 as *mut c_void)
                };
                let mut cue: Vec<_> = "搜尋話術".encode_utf16().collect();
                let old = SelectObject(dc, theme.input.0.into());
                SetBkMode(dc, TRANSPARENT);
                SetTextColor(dc, rgb(theme.palette.muted));
                DrawTextW(dc, &mut cue, &mut area, DT_SINGLELINE | DT_NOPREFIX);
                SelectObject(dc, old);
                if msg == WM_PAINT {
                    ReleaseDC(Some(hwnd), dc);
                }
                let _ = ShowCaret(Some(hwnd));
            }
        }
        result
    }
}

/// 32 位元版的 `SetWindowLongPtrW` 收發 i32，64 位元版是 isize。
#[allow(clippy::unnecessary_cast)]
fn replace_long(hwnd: HWND, index: WINDOW_LONG_PTR_INDEX, value: isize) -> isize {
    unsafe { SetWindowLongPtrW(hwnd, index, value as _) as isize }
}

fn send(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    unsafe { SendMessageW(hwnd, msg, Some(WPARAM(w)), Some(LPARAM(l))).0 }
}

fn has(item: &DRAWITEMSTRUCT, state: ODS_FLAGS) -> bool {
    item.itemState.0 & state.0 != 0
}

fn text_of(hwnd: HWND) -> String {
    unsafe {
        let mut buffer = vec![0; GetWindowTextLengthW(hwnd) as usize + 1];
        let length = GetWindowTextW(hwnd, &mut buffer) as usize;
        String::from_utf16_lossy(&buffer[..length])
    }
}

fn point(l: LPARAM) -> POINT {
    POINT {
        x: (l.0 & 0xffff) as i16 as i32,
        y: (l.0 >> 16 & 0xffff) as i16 as i32,
    }
}

fn lines_to_lf(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

fn lines_to_crlf(text: &str) -> String {
    lines_to_lf(text).replace('\n', "\r\n")
}

fn preview(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(80)
        .collect()
}

fn clip(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    text.chars().take(limit).chain(['…']).collect()
}

/// `query` 已轉小寫；以空白分開的每個詞都要出現在標題、內容或代碼。
fn code_label(entry: &Entry) -> &str {
    if entry.code.is_empty() {
        "待修正"
    } else {
        &entry.code
    }
}

fn matches(entry: &Entry, query: &str) -> bool {
    let fields = [entry.title.as_str(), &entry.text, code_label(entry)].map(str::to_lowercase);
    query
        .split_whitespace()
        .all(|word| fields.iter().any(|field| field.contains(word)))
}

fn work_area(hwnd: HWND) -> RECT {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let _ = GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info);
    }
    info.rcWork
}

/// 由 96 DPI 的內容尺寸換算含標題列的實際尺寸。
fn outer_size(width: i32, height: i32, dpi: u32) -> SIZE {
    let mut area = RECT {
        right: dp(width, dpi as i32),
        bottom: dp(height, dpi as i32),
        ..Default::default()
    };
    unsafe {
        let _ = AdjustWindowRectExForDpi(
            &mut area,
            WS_OVERLAPPEDWINDOW,
            false,
            WINDOW_EX_STYLE(0),
            dpi,
        );
    }
    SIZE {
        cx: area.right - area.left,
        cy: area.bottom - area.top,
    }
}

/// Windows 標準開檔視窗；按取消回傳 `None`。
fn pick_file(owner: HWND) -> Option<PathBuf> {
    let mut path = vec![0u16; 32_768];
    let mut request = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: w!("話術檔 (*.txt)\0*.txt\0"),
        lpstrFile: PWSTR(path.as_mut_ptr()),
        nMaxFile: path.len() as u32,
        lpstrTitle: w!("選擇要匯入的話術檔"),
        lpstrDefExt: w!("txt"),
        Flags: OFN_EXPLORER
            | OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_HIDEREADONLY
            | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    if !unsafe { GetOpenFileNameW(&mut request) }.as_bool() {
        return None;
    }
    let end = path.iter().position(|&unit| unit == 0)?;
    Some(OsString::from_wide(&path[..end]).into())
}

/// 已經開著就叫出原本那個，避免兩個視窗互相蓋掉修改。
fn already_open() -> bool {
    unsafe {
        // 互斥鎖要留到程式結束，由系統回收。
        let mutex = HSTRING::from(format!("Local\\{CLASS}"));
        if CreateMutexW(None, false, &mutex).is_err() || GetLastError() != ERROR_ALREADY_EXISTS {
            return false;
        }
        let class_name = HSTRING::from(CLASS);
        for _ in 0..40 {
            if let Ok(window) = FindWindowW(&class_name, None) {
                if IsIconic(window).as_bool() {
                    let _ = ShowWindow(window, SW_RESTORE);
                }
                let _ = SetForegroundWindow(window);
                break;
            }
            Sleep(50);
        }
        true
    }
}

pub fn run() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    if already_open() {
        return;
    }
    let opener: Opener = Box::new(|| {
        let disk = Disk {
            library: Library::open()?,
            import: None,
        };
        Ok(Box::new(disk) as Box<dyn Store>)
    });
    let app = Rc::new(App::new(opener, Box::new(pick_file)));
    let work = work_area(unsafe { GetForegroundWindow() });
    if app
        .create(POINT {
            x: work.left,
            y: work.top,
        })
        .is_err()
    {
        return;
    }
    unsafe {
        let window = app.hwnd.get();
        let size = outer_size(960, 680, GetDpiForWindow(window));
        let (width, height) = (
            size.cx.min(work.right - work.left),
            size.cy.min(work.bottom - work.top),
        );
        let _ = SetWindowPos(
            window,
            None,
            work.left + (work.right - work.left - width) / 2,
            work.top + (work.bottom - work.top - height) / 2,
            width,
            height,
            SWP_NOZORDER,
        );
        let _ = ShowWindow(window, SW_SHOWDEFAULT);
        let _ = SetForegroundWindow(window);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if !app.before(&msg) {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
                app.after(&msg);
            }
        }
    }
}
