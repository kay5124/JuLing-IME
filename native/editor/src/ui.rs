//! 話術庫視窗：左邊挑話術，右邊直接改。
//!
//! 控制項會在 `SendMessageW` 期間同步回呼視窗程序，所以狀態全用 Cell／RefCell，
//! 借用必須在呼叫任何會送訊息的 Win32 函式之前結束。

mod export;
mod layout;
mod organize;
mod paint;
#[cfg(test)]
mod tests;

use crate::library::{Entry, ImportPlan, Library};
use export::Export;
use layout::Layout;
use organize::{category_name, Filter, Tag};
use paint::{dp, inset, measure, rgb, Canvas, Palette, Theme};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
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
const FILTER_LABEL: i32 = 124;
const FILTER: i32 = 125;
const SHOW_ALL: i32 = 126;
const CHECK_ALL: i32 = 127;
const CATEGORY_LABEL: i32 = 128;
const CATEGORY: i32 = 129;
const STAR: i32 = 130;
const UNTICK: i32 = 131;
const BATCH_HINT: i32 = 132;
const MOVE_LABEL: i32 = 133;
const MOVE: i32 = 134;
const MOVE_GO: i32 = 135;
const MOVE_HINT: i32 = 136;
const STAR_ON: i32 = 137;
const STAR_OFF: i32 = 138;
const DELETE_MANY: i32 = 139;
const EXPORT: i32 = 140;
const FIRST: i32 = SEARCH_LABEL;
const LAST: i32 = EXPORT;

const EDITS: [i32; 4] = [SEARCH, TITLE, BODY, CODE];
/// 下拉選單；`COMBO_EDITS` 除了挑選也能直接輸入。
const COMBOS: [i32; 3] = [FILTER, CATEGORY, MOVE];
const COMBO_EDITS: [i32; 2] = [CATEGORY, MOVE];
const BUTTONS: [i32; 19] = [
    CLEAR,
    ADD,
    IMPORT,
    EXPORT,
    RESET,
    SAVE,
    ASK_C,
    ASK_B,
    ASK_A,
    COPY,
    DELETE,
    SHOW_ALL,
    CHECK_ALL,
    STAR,
    UNTICK,
    MOVE_GO,
    STAR_ON,
    STAR_OFF,
    DELETE_MANY,
];

/// 清單列左側這個寬度內都算點到勾選框。
const CHECK_ZONE: i32 = 44;
const NEW_CATEGORY: u32 = WM_APP + 1;

type Outcome<T> = std::result::Result<T, String>;

/// 測試以記憶體內的假資料替換，避免碰到使用者真正的話術檔。
trait Store {
    fn entries(&self) -> &[Entry];
    fn suggest_code(&self) -> String;
    /// 空字串是未分類。
    fn category(&self, index: usize) -> &str;
    fn starred(&self, index: usize) -> bool;
    fn categories(&self) -> Vec<String>;
    fn save(
        &mut self,
        index: Option<usize>,
        entry: Entry,
        category: &str,
        starred: bool,
    ) -> Outcome<usize>;
    /// `None` 表示維持原值。
    fn organize(
        &mut self,
        indices: &[usize],
        category: Option<&str>,
        starred: Option<bool>,
    ) -> Outcome<()>;
    fn delete(&mut self, index: usize) -> Outcome<()>;
    fn delete_many(&mut self, indices: &[usize]) -> Outcome<()>;
    /// 只計算新增與略過的筆數，確認後才由 `apply_import` 寫入。
    fn preview_import(&mut self, path: &Path) -> Outcome<(usize, usize)>;
    fn apply_import(&mut self) -> Outcome<()>;
    /// 只建立新檔，回傳匯出的筆數。
    fn export(&self, path: &Path, indices: &[usize]) -> Outcome<usize>;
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
    fn category(&self, index: usize) -> &str {
        self.library.category(index)
    }
    fn starred(&self, index: usize) -> bool {
        self.library.starred(index)
    }
    fn categories(&self) -> Vec<String> {
        self.library.categories()
    }
    fn save(
        &mut self,
        index: Option<usize>,
        entry: Entry,
        category: &str,
        starred: bool,
    ) -> Outcome<usize> {
        self.library.save_organized(index, entry, category, starred)
    }
    fn organize(
        &mut self,
        indices: &[usize],
        category: Option<&str>,
        starred: Option<bool>,
    ) -> Outcome<()> {
        self.library.organize(indices, category, starred)
    }
    fn delete(&mut self, index: usize) -> Outcome<()> {
        self.library.delete(index)
    }
    fn delete_many(&mut self, indices: &[usize]) -> Outcome<()> {
        self.library.delete_many(indices)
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
    fn export(&self, path: &Path, indices: &[usize]) -> Outcome<usize> {
        self.library.export(path, indices)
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
    Tick(usize),
    TickAll,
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
    Export(Export),
    Delete,
    DeleteMany,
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
            Self::Export(Export { problem: None, .. }) => &["選擇存檔位置", "取消"],
            Self::Export(_) => &["重新選擇", "取消"],
            Self::Delete | Self::DeleteMany => &["刪除", "取消"],
            Self::Failed(_) => &["知道了", "重新讀取"],
            Self::Broken(_) => &["再試一次", "關閉"],
        }
    }

    fn destructive(&self) -> bool {
        matches!(
            self,
            Self::Delete | Self::DeleteMany | Self::Ask(After::Reset)
        )
    }
}

struct App {
    hwnd: Cell<HWND>,
    ready: Cell<bool>,
    opener: Opener,
    picker: Picker,
    saver: Picker,
    store: RefCell<Option<Box<dyn Store>>>,
    theme: RefCell<Rc<Theme>>,
    /// 搜尋後看得到的話術，內容是未篩選清單的索引。
    view: RefCell<Vec<usize>>,
    /// 目前清單是用哪個搜尋字與篩選算出來的。
    viewed: RefCell<(String, Filter)>,
    filter: RefCell<Filter>,
    filters: RefCell<Vec<Filter>>,
    /// 勾選的話術；一定都在 `view` 裡，有勾選時右邊改成整理畫面。
    ticks: RefCell<BTreeSet<usize>>,
    /// 按下滑鼠時已處理成勾選，放開時不再交給清單。
    ticking: Cell<bool>,
    /// `None` 表示正在寫一筆新的。
    current: Cell<Option<usize>>,
    last: Cell<usize>,
    baseline: RefCell<Entry>,
    baseline_tag: RefCell<Tag>,
    /// 表單上的星號，儲存後才寫入。
    starred: Cell<bool>,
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
    fn new(opener: Opener, picker: Picker, saver: Picker) -> Self {
        Self {
            hwnd: Cell::default(),
            ready: Cell::new(false),
            opener,
            picker,
            saver,
            store: RefCell::new(None),
            theme: RefCell::new(Rc::new(Theme::new(Palette::system(), 96))),
            view: RefCell::default(),
            viewed: RefCell::default(),
            filter: RefCell::default(),
            filters: RefCell::default(),
            ticks: RefCell::default(),
            ticking: Cell::new(false),
            current: Cell::new(None),
            last: Cell::new(0),
            baseline: RefCell::default(),
            baseline_tag: RefCell::default(),
            starred: Cell::new(false),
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
        let combo = (CBS_OWNERDRAWFIXED | CBS_HASSTRINGS) as u32
            | WS_VSCROLL.0
            | WS_TABSTOP.0
            | WS_CLIPCHILDREN.0;
        let pick = CBS_DROPDOWNLIST as u32 | combo;
        let type_or_pick = (CBS_DROPDOWN | CBS_AUTOHSCROLL) as u32 | combo;
        const NO_PREFIX: u32 = 0x80;
        let controls = [
            (SEARCH_LABEL, w!("STATIC"), "搜尋話術", NO_PREFIX),
            (SEARCH, w!("EDIT"), "", line),
            (CLEAR, w!("BUTTON"), "清除搜尋", button),
            (ADD, w!("BUTTON"), "新增話術", button),
            (IMPORT, w!("BUTTON"), "匯入", button),
            (EXPORT, w!("BUTTON"), "匯出", button),
            (FILTER_LABEL, w!("STATIC"), "只看這一類", NO_PREFIX),
            (FILTER, w!("COMBOBOX"), "", pick),
            (CHECK_ALL, w!("BUTTON"), "", button),
            (SHOW_ALL, w!("BUTTON"), "顯示全部話術", button),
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
            (CATEGORY_LABEL, w!("STATIC"), "分類", NO_PREFIX),
            (CATEGORY, w!("COMBOBOX"), "", type_or_pick),
            (STAR, w!("BUTTON"), "", button),
            (CODE_LABEL, w!("STATIC"), "快捷代碼", NO_PREFIX),
            (CODE, w!("EDIT"), "", line),
            (CODE_HINT, w!("STATIC"), "", NO_PREFIX),
            (BATCH_HINT, w!("STATIC"), layout::BATCH_NOTE, NO_PREFIX),
            (MOVE_LABEL, w!("STATIC"), "移到分類", NO_PREFIX),
            (MOVE, w!("COMBOBOX"), "", type_or_pick),
            (MOVE_GO, w!("BUTTON"), "移動", button),
            (MOVE_HINT, w!("STATIC"), layout::MOVE_NOTE, NO_PREFIX),
            (STAR_ON, w!("BUTTON"), "加上星號", button),
            (STAR_OFF, w!("BUTTON"), "取消星號", button),
            (DELETE_MANY, w!("BUTTON"), "", button),
            (UNTICK, w!("BUTTON"), "取消勾選", button),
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
                if COMBOS.contains(&id) {
                    organize::adopt_combo(hwnd);
                }
            }
        }
        self.loading.set(false);
        Ok(())
    }

    fn start(&self) {
        self.ticks.borrow_mut().clear();
        match (self.opener)() {
            Ok(store) => {
                let first = store
                    .entries()
                    .iter()
                    .position(|entry| entry.code.is_empty());
                *self.store.borrow_mut() = Some(store);
                self.update_list();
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
        self.store.borrow().is_some()
            && (self.values() != *self.baseline.borrow()
                || self.tag() != *self.baseline_tag.borrow())
    }

    /// 以畫面上現在的內容當作「沒有修改」。
    fn settle(&self) {
        let (entry, tag) = (self.values(), self.tag());
        *self.baseline.borrow_mut() = entry;
        *self.baseline_tag.borrow_mut() = tag;
    }

    fn fill(&self, entry: &Entry, (category, starred): &Tag) {
        self.loading.set(true);
        self.set_text(TITLE, &entry.title);
        self.set_text(BODY, &lines_to_crlf(&entry.text));
        self.set_text(CODE, &entry.code);
        self.set_text(CATEGORY, category_name(category));
        self.starred.set(*starred);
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
        self.fill(&entry, &self.stored_tag(index));
        self.settle();
        self.shown();
    }

    /// 開一筆空白或以既有內容起頭的草稿，代碼一律重新配。
    fn draft(&self, from: Option<Entry>) {
        let code = match self.store.borrow().as_ref() {
            Some(store) => store.suggest_code(),
            None => return,
        };
        let copied = from.is_some();
        let tag = match self.current.get().filter(|_| copied) {
            Some(index) => (self.stored_tag(index).0, false),
            None => self.filter_tag(),
        };
        let mut entry = from.unwrap_or_default();
        entry.code = code.clone();
        self.current.set(None);
        self.fill(&entry, &tag);
        *self.baseline.borrow_mut() = Entry {
            code,
            ..Entry::default()
        };
        *self.baseline_tag.borrow_mut() = tag;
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
        if let Some(problem) = self.category_problem(CATEGORY) {
            self.set_bar(Bar::Notice(problem));
            return false;
        }
        let (category, starred) = self.tag();
        let mut done = "✓ 已儲存".to_owned();
        let current = self.current.get();
        if current.is_none() || self.dirty() || self.repairing() {
            entry.title = entry.title.trim().to_owned();
            entry.code = entry.code.trim().to_owned();
            let result = match self.store.borrow_mut().as_mut() {
                Some(store) => store.save(current, entry, &category, starred),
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
            let tag = self.stored_tag(index);
            if let Some(saved) = self.entry(index) {
                let query = self.text(SEARCH).to_lowercase();
                self.fill(&saved, &tag);
                self.settle();
                if matches(&saved, &query) {
                    self.update_list();
                } else {
                    self.clear_search();
                }
            }
            // 篩選不跟著換，才能在「未分類」裡一則接一則整理。
            if !self.view.borrow().contains(&index) {
                done = format!("✓ 已存到「{}」", clip(category_name(&tag.0), 8));
            }
        }
        self.set_bar(Bar::Done(done));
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
        self.update_list();
        match self.count() {
            0 => self.draft(None),
            _ => {
                self.open(self.nearest(index));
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
        *self.filter.borrow_mut() = Filter::All;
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
        // 別處改過後順序可能不同，舊的勾選不能沿用。
        self.ticks.borrow_mut().clear();
        if !dirty {
            self.update_list();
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
            *self.baseline_tag.borrow_mut() = Tag::default();
        }
        self.update_list();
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
            After::Tick(index) => self.tick(index),
            After::TickAll => self.tick_all(),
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
                let viewed = self.viewed.borrow().clone();
                if !self.save() {
                    return;
                }
                // 儲存時清掉了搜尋字，就不能替使用者全選一份他沒看過的清單。
                if after == After::TickAll && viewed != *self.viewed.borrow() {
                    return;
                }
                let moved = target.and_then(|entry| self.position(&entry));
                self.apply(moved.map_or(after, After::Select));
                if matches!(after, After::Select(_) | After::Add | After::Copy) {
                    self.set_bar(Bar::Done("✓ 已儲存".into()));
                }
            }
            (Bar::Import { added, .. }, ASK_A) => self.apply_import(added),
            (Bar::Export(export), ASK_A) => self.export(export),
            (Bar::Ask(after), ASK_B) if after != After::Reset => self.apply(after),
            (Bar::Delete, ASK_A) => self.delete(),
            (Bar::DeleteMany, ASK_A) => self.delete_ticked(),
            (Bar::Failed(_), ASK_B) => self.reload(),
            (Bar::Broken(_), ASK_A) => self.start(),
            (Bar::Broken(_), _) => self.apply(After::Close),
            _ => {
                self.set_bar(Bar::Idle);
                self.set_focus(self.home());
            }
        }
    }

    /// 關掉提示後回到還需要處理的欄位。
    fn home(&self) -> i32 {
        match self.batch() {
            true if self.category_problem(MOVE).is_some() => MOVE,
            true => LIST,
            false if self.category_problem(CATEGORY).is_some() => CATEGORY,
            false => BODY,
        }
    }

    fn command(&self, id: i32, notice: u32) {
        if self.loading.get() {
            return;
        }
        match (id, notice) {
            (SEARCH, EN_CHANGE) => self.conditions_changed(),
            (TITLE | BODY | CODE, EN_CHANGE) => self.typed(id),
            (FILTER, CBN_CLOSEUP) => self.choose_filter(),
            (FILTER, CBN_SELCHANGE) if !self.dropped(FILTER) => self.choose_filter(),
            (CATEGORY | MOVE, CBN_SELCHANGE) => self.picked_category(id),
            (CATEGORY | MOVE, CBN_EDITCHANGE) => self.typed(id),
            (_, EN_SETFOCUS | EN_KILLFOCUS) if EDITS.contains(&id) => self.redraw_frames(),
            (LIST, LBN_SELCHANGE) => self.picked(),
            (CLEAR, BN_CLICKED) => {
                self.clear_search();
                self.refresh();
                self.set_focus(SEARCH);
            }
            (SHOW_ALL, BN_CLICKED) => self.show_all(),
            (CHECK_ALL, BN_CLICKED) if self.all_ticked() => self.untick(),
            (CHECK_ALL, BN_CLICKED) => self.request(After::TickAll),
            (UNTICK, BN_CLICKED) => self.untick(),
            (MOVE_GO, BN_CLICKED) => self.move_ticked(),
            (STAR_ON, BN_CLICKED) => self.star_ticked(true),
            (STAR_OFF, BN_CLICKED) => self.star_ticked(false),
            (DELETE_MANY, BN_CLICKED) => self.set_bar(Bar::DeleteMany),
            (STAR, BN_CLICKED) => {
                self.starred.set(!self.starred.get());
                self.typed(STAR);
            }
            (ADD, BN_CLICKED) => {
                self.untick();
                if self.current.get().is_none() && !self.dirty() {
                    self.set_focus(TITLE);
                } else {
                    self.request(After::Add);
                }
            }
            (IMPORT, BN_CLICKED) => {
                self.untick();
                self.request(After::Import);
            }
            (EXPORT, BN_CLICKED) => self.ask_export(),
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
        // 勾選中用方向鍵只是移動位置，不開啟話術。
        if self.batch() {
            return;
        }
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
        let id = self.id_of(focus);
        // 展開的下拉清單自己處理 Enter 與 Esc。
        if self.dropped(id) && [VK_RETURN, VK_ESCAPE].contains(&key) {
            return false;
        }
        if ctrl {
            match key {
                VK_A if EDITS.contains(&id) || COMBO_EDITS.contains(&id) => {
                    send(focus, EM_SETSEL, 0, -1);
                }
                VK_A if id == LIST => self.request(After::TickAll),
                VK_S if self.store.borrow().is_some() => {
                    if !self.batch() {
                        self.save();
                    }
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
                let from = (!focus.is_invalid()).then(|| match COMBOS.contains(&id) {
                    true => self.item(id),
                    false => focus,
                });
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
                    self.set_focus(self.home());
                } else if id == SEARCH && !self.text(SEARCH).is_empty() {
                    self.command(CLEAR, BN_CLICKED);
                } else {
                    self.untick();
                }
            }
            VK_SPACE if id == LIST => {
                self.keyboard.set(true);
                let row = send(focus, LB_GETCURSEL, 0, 0);
                let index = self.view.borrow().get(row as usize).copied();
                if let Some(index) = index {
                    self.request(After::Tick(index));
                }
            }
            VK_RETURN if id == FILTER => {
                send(focus, CB_SHOWDROPDOWN, 1, 0);
            }
            VK_RETURN if id == CATEGORY => {
                self.save();
            }
            VK_RETURN if id == MOVE => self.move_ticked(),
            VK_RETURN if BUTTONS.contains(&id) => {
                send(focus, BM_CLICK, 0, 0);
            }
            VK_RETURN if id == TITLE || id == LIST => self.set_focus(BODY),
            VK_RETURN if id == CODE => {
                self.save();
            }
            VK_RETURN if id == SEARCH => {
                let first = self.view.borrow().first().copied();
                if self.batch() {
                    self.set_focus(LIST);
                } else if let Some(index) = first {
                    if self.current.get() != Some(index) {
                        self.request(After::Select(index));
                    }
                    if self.bar.borrow().choices().is_empty() {
                        self.set_focus(BODY);
                    }
                }
            }
            VK_DOWN if id == SEARCH && self.visible(LIST) => self.set_focus(LIST),
            VK_DELETE if id == LIST && self.batch() => self.set_bar(Bar::DeleteMany),
            VK_DELETE if id == LIST && self.listed() => self.set_bar(Bar::Delete),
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

    /// 正在編輯的話術是否列在左邊。
    fn listed(&self) -> bool {
        self.current
            .get()
            .is_some_and(|index| self.view.borrow().contains(&index))
    }

    /// 依搜尋與篩選重列清單，並讓勾選只留在看得到的話術上。
    fn update_list(&self) {
        self.update_filters();
        let query = self.text(SEARCH).to_lowercase();
        let filter = self.filter.borrow().clone();
        let rows: Vec<(usize, String)> = match self.store.borrow().as_ref() {
            Some(store) => {
                let mut ticks = self.ticks.borrow_mut();
                let rows: Vec<_> = store
                    .entries()
                    .iter()
                    .enumerate()
                    .filter(|(index, entry)| {
                        filter.accepts(entry, store.category(*index), store.starred(*index))
                            && matches(entry, &query)
                    })
                    .map(|(index, entry)| {
                        let mut label = String::new();
                        for (on, state) in [
                            (ticks.contains(&index), "已勾選，"),
                            (entry.code.is_empty(), "待修正，"),
                            (store.starred(index), "星號，"),
                        ] {
                            if on {
                                label.push_str(state);
                            }
                        }
                        label += &format!("{}，{}", entry.title, preview(&entry.text));
                        (index, label)
                    })
                    .collect();
                ticks.retain(|index| rows.binary_search_by_key(index, |row| row.0).is_ok());
                rows
            }
            None => Vec::new(),
        };
        let list = self.item(LIST);
        *self.view.borrow_mut() = rows.iter().map(|row| row.0).collect();
        let viewed = (query, filter);
        let kept = viewed == self.viewed.replace(viewed.clone());
        let top = send(list, LB_GETTOPINDEX, 0, 0);
        let caret = send(list, LB_GETCURSEL, 0, 0);
        send(list, WM_SETREDRAW, 0, 0);
        send(list, LB_RESETCONTENT, 0, 0);
        for (_, label) in &rows {
            let label = HSTRING::from(label);
            send(list, LB_ADDSTRING, 0, label.as_ptr() as isize);
        }
        if self.batch() {
            let caret = if kept { caret } else { 0 };
            send(list, LB_SETCURSEL, caret as usize, 0);
        } else {
            self.sync_selection();
        }
        if kept {
            send(list, LB_SETTOPINDEX, top as usize, 0);
        }
        send(list, WM_SETREDRAW, 1, 0);
        self.hot_row.set(-1);
        self.relayout(true);
        self.redraw();
    }

    fn clear_search(&self) {
        self.loading.set(true);
        self.set_text(SEARCH, "");
        self.loading.set(false);
        self.update_list();
    }

    fn sync_selection(&self) {
        if self.batch() {
            return;
        }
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
            Bar::Delete | Bar::DeleteMany => Some(ASK_B),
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
            Bar::Idle if self.batch() => String::new(),
            Bar::Idle if self.repairing() => "儲存前會自動備份".into(),
            Bar::Idle if self.dirty() => "還沒儲存".into(),
            Bar::Idle => String::new(),
            Bar::Done(text) | Bar::Notice(text) => text.clone(),
            Bar::Import { added, skipped } => {
                format!("新增 {added} 則、略過重複 {skipped} 則，原有話術不會被改掉。")
            }
            Bar::Export(export) => self.export_question(export),
            Bar::Ask(After::Reset) => "要放棄剛才輸入的內容嗎？".into(),
            Bar::Ask(_) => format!("{}還沒儲存，要先儲存嗎？", title()),
            Bar::Delete => format!("要刪除{}嗎？刪除前會自動備份。", title()),
            Bar::DeleteMany => self.delete_question(),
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
        let ticked = self.ticks.borrow().len();
        let heading = match (broken, draft) {
            (true, _) => "打不開話術庫".to_owned(),
            _ if ticked > 0 => format!("已勾選 {ticked} 則"),
            (_, true) => "新增話術".to_owned(),
            _ if self.repairing() => "待修正".to_owned(),
            _ => "修改話術".to_owned(),
        };
        self.set_text(HEADING, &heading);
        self.set_text(DELETE_MANY, &format!("刪除這 {ticked} 則"));
        let check_all = if self.all_ticked() {
            "取消全選".to_owned()
        } else {
            format!("全選這 {} 則", self.view.borrow().len())
        };
        self.set_text(CHECK_ALL, &check_all);
        let star = if self.starred.get() {
            "已標星號"
        } else {
            "標星號"
        };
        self.set_text(STAR, star);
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
        self.deselect_combos();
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
                batch: self.ticks.borrow().len(),
                filled: self.count() > 0,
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
            let mut area = area.unwrap_or_default();
            if COMBOS.contains(&id) {
                // 下拉選單的高度包含展開後的清單，收合高度由選取欄決定。
                area.bottom += organize::combo_drop(theme.dpi);
            }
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
        self.seat_combos(&theme);
        self.deselect_combos();
        let focused = self.id_of(focus);
        let lost = layout
            .controls()
            .iter()
            .any(|(id, area)| area.is_none() && *id == focused);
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
                TITLE_LABEL | BODY_LABEL | MOVE_LABEL => &theme.strong,
                SEARCH | TITLE | BODY | CODE | CATEGORY | MOVE => &theme.input,
                CATEGORY_LABEL | CODE_LABEL | CODE_HINT | BATCH_HINT | MOVE_HINT => &theme.small,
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
        self.style_combos(&theme, scroll);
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
            Bar::Ask(_) | Bar::Notice(_) | Bar::Import { .. } | Bar::Export(_) => palette.ask,
            Bar::Delete | Bar::DeleteMany | Bar::Failed(_) => palette.alert,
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
                let query = clip(self.text(SEARCH).trim(), 12);
                let filter = self.filter.borrow();
                let text = if self.count() == 0 {
                    "還沒有話術。\n在右邊填好標題和回覆內容，按「儲存」就會出現在這裡。\n\n已經有話術檔？按上面的「匯入」。"
                        .to_owned()
                } else if query.is_empty() {
                    format!("「{}」裡沒有話術。", filter.name())
                } else if *filter == Filter::All {
                    format!("找不到「{query}」\n換個詞試試看。")
                } else {
                    format!("「{}」裡找不到\n「{query}」", filter.name())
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
            ADD | IMPORT | EXPORT | SHOW_ALL | CHECK_ALL => p.pane,
            CLEAR => p.field,
            COPY | DELETE | UNTICK | STAR | MOVE_GO | STAR_ON | STAR_OFF | DELETE_MANY => p.back,
            _ => self.foot_color(),
        };
        let quiet = if hot { p.row_hot } else { under };
        let (fill, ink, border) = match id {
            ASK_A if self.bar.borrow().destructive() => (p.danger, p.back, p.danger),
            SAVE | ASK_A | MOVE_GO if hot => (p.fill_hot, p.on_fill, p.fill_hot),
            SAVE | ASK_A | MOVE_GO => (p.fill, p.on_fill, p.fill),
            DELETE_MANY if hot => (p.row_hot, p.danger, p.danger),
            DELETE_MANY => (p.field, p.danger, p.danger),
            COPY | UNTICK | CHECK_ALL => (quiet, p.text, quiet),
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
            CHECK_ALL => {
                let state = match (self.batch(), self.all_ticked()) {
                    (_, true) => Some(true),
                    (true, _) => None,
                    _ => Some(false),
                };
                let square = RECT {
                    left: d(14),
                    ..area
                };
                let ink = if state == Some(false) { p.edge } else { p.text };
                self.checkbox(&mut canvas, square, state, ink, p.field);
                let text_area = RECT {
                    left: d(CHECK_ZONE),
                    ..area
                };
                let line = DT_VCENTER | DT_SINGLELINE;
                canvas.text(&theme.body, p.text, &text, text_area, line);
            }
            ADD | STAR | STAR_ON | STAR_OFF => {
                let glyph = match id {
                    ADD => "\u{e710}",
                    STAR if !self.starred.get() => "\u{e734}",
                    STAR_OFF => "\u{e734}",
                    _ => "\u{e735}",
                };
                let (icon, gap) = (d(16), d(8));
                let width = measure(&theme.body, &text, 0).cx;
                let left = (area.right - icon - gap - width) / 2;
                let icon_area = RECT {
                    left,
                    right: left + icon,
                    ..area
                };
                canvas.text(&theme.icon, p.accent, glyph, icon_area, center);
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
            SAVE | ASK_A | MOVE_GO => canvas.text(&theme.strong, ink, &text, area, center),
            _ => canvas.text(&theme.body, ink, &text, area, center),
        }
        canvas.blit(item.hDC, item.rcItem.left, item.rcItem.top);
    }

    fn draw_row(&self, item: &DRAWITEMSTRUCT) {
        let row = item.itemID as usize;
        let index = self.view.borrow().get(row).copied();
        let Some((index, entry)) = index.and_then(|index| Some((index, self.entry(index)?))) else {
            return;
        };
        let (category, starred) = self.stored_tag(index);
        let ticked = self.ticks.borrow().contains(&index);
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
        // 勾選中改由勾選決定底色，避免把「目前位置」誤認成已勾選。
        let selected = if self.batch() {
            ticked
        } else {
            has(item, ODS_SELECTED)
        };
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
        let square = RECT {
            left: d(14),
            ..card
        };
        let box_ink = if selected { ink } else { p.edge };
        self.checkbox(&mut canvas, square, Some(ticked), box_ink, fill);
        let label = code_label(&entry);
        let code_width = measure(&theme.small, label, 0).cx.min(d(72));
        let right = area.right - d(14);
        let star_width = if starred { d(22) } else { 0 };
        let title = RECT {
            left: d(CHECK_ZONE),
            top: d(9),
            right: right - code_width - star_width - d(10),
            bottom: d(35),
        };
        if starred {
            let star = RECT {
                left: title.right + d(6),
                right: title.right + d(6) + d(18),
                ..title
            };
            let center = DT_CENTER | DT_VCENTER | DT_SINGLELINE;
            let ink = if selected { ink } else { p.accent };
            canvas.text(&theme.icon, ink, "\u{e735}", star, center);
        }
        let code = RECT {
            left: right - code_width,
            right,
            ..title
        };
        // 已經只看某一類時，每列再寫一次分類只是重複。
        let filed = !category.is_empty() && !matches!(*self.filter.borrow(), Filter::Category(_));
        let category_width = if filed {
            measure(&theme.small, &category, 0).cx.min(d(84))
        } else {
            0
        };
        let body = RECT {
            top: d(35),
            right: right - category_width - if filed { d(10) } else { 0 },
            bottom: d(59),
            ..title
        };
        let place = RECT {
            left: right - category_width,
            right,
            ..body
        };
        canvas.text(&theme.small, ink, &category, place, line);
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
        let own = unsafe { GetParent(control) }.unwrap_or_default() == self.hwnd.get();
        let (text, back) = match unsafe { GetDlgCtrlID(control) } {
            // 下拉選單裡的輸入欄與清單，訊息由下拉選單轉送過來。
            _ if !own => (p.text, p.field),
            LIST => (p.text, p.pane),
            SEARCH | TITLE | BODY | CODE => (p.text, p.field),
            TITLE_ERROR | BODY_ERROR => (p.danger, p.back),
            CATEGORY_LABEL | CODE_LABEL | CODE_HINT | BATCH_HINT | MOVE_HINT => (p.muted, p.back),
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
        let target = [id, ASK_A, LIST, TITLE, SEARCH]
            .into_iter()
            .find(|&id| self.visible(id))
            .unwrap_or(ASK_A);
        let target = self.item(target);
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
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                self.keyboard.set(false);
                return self.press_row(msg);
            }
            WM_LBUTTONUP if self.ticking.replace(false) => return true,
            WM_MOUSEMOVE => self.hover(msg.hwnd, msg.lParam),
            WM_MOUSELEAVE => self.hover(HWND::default(), LPARAM(0)),
            _ => {}
        }
        false
    }

    /// 點勾選框就勾選；已經在勾選時，點整列都算。
    fn press_row(&self, msg: &MSG) -> bool {
        self.ticking.set(false);
        let list = self.item(LIST);
        if msg.hwnd != list
            || !self.batch() && point(msg.lParam).x >= dp(CHECK_ZONE, self.theme().dpi)
        {
            return false;
        }
        let row = self.row_at(list, msg.lParam);
        let index = self.view.borrow().get(row as usize).copied();
        let Some(index) = index else {
            return false;
        };
        self.ticking.set(true);
        self.set_focus(LIST);
        self.request(After::Tick(index));
        true
    }

    fn row_at(&self, list: HWND, at: LPARAM) -> i32 {
        let hit = send(list, LB_ITEMFROMPOINT, 0, at.0);
        if hit >> 16 & 1 == 0 {
            (hit & 0xffff) as i32
        } else {
            -1
        }
    }

    /// 用滑鼠點清單後直接把游標放進內容，少點一次。
    fn after(&self, msg: &MSG) {
        if msg.message == WM_LBUTTONUP
            && !self.hwnd.get().is_invalid()
            && msg.hwnd == self.item(LIST)
            && self.current.get().is_some()
            && !self.batch()
            && self.bar.borrow().choices().is_empty()
        {
            self.set_focus(BODY);
        }
    }

    fn hover(&self, hwnd: HWND, at: LPARAM) {
        let list = self.item(LIST);
        let row = if hwnd == list {
            self.row_at(list, at)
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
                    match item.CtlID as i32 {
                        LIST => self.draw_row(item),
                        id if COMBOS.contains(&id) => self.draw_choice(item),
                        _ => self.draw_button(item),
                    }
                    return LRESULT(1);
                }
                NEW_CATEGORY => self.new_category(w.0 as i32),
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
                    let id = self.id_of(self.focus.get());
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
    let app = Rc::new(App::new(
        opener,
        Box::new(pick_file),
        Box::new(export::pick_target),
    ));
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
