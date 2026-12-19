//! 句翎注音的設定視窗：左邊挑分類，右邊直接改。
//!
//! 儲存、檢查這類動作全部在背景執行緒跑，結果以 `WM_DONE` 送回視窗。
//! 控制項會在 `SendMessageW` 期間同步回呼視窗程序，借用必須在呼叫 Win32 函式之前結束。

mod layout;
// 與話術庫視窗共用配色、字型與畫布；`ui::paint` 沒有對外公開，所以直接引用同一個檔案。
#[allow(dead_code, clippy::duplicate_mod)]
#[path = "ui/paint.rs"]
mod paint;
#[cfg(test)]
pub(crate) mod tests;

use layout::{Card, Content, Layout};
use paint::{dp, inset, measure, rgb, Canvas, Palette, Theme};
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    panic::UnwindSafe,
    rc::Rc,
    sync::mpsc::{channel, Receiver, Sender},
    thread::JoinHandle,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{LibraryLoader::*, Threading::*},
        UI::{Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

const CLASS: &str = concat!("JuLingSettings-", env!("CARGO_PKG_VERSION"));
const NAME: PCWSTR = w!("句翎注音設定");
const WM_DONE: u32 = WM_APP + 1;
const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_OVERLAPPEDWINDOW.0 | WS_CLIPCHILDREN.0 | WS_VSCROLL.0);

/// 96 DPI 的內容尺寸。
const START_SIZE: (i32, i32) = (860, 640);
const MIN_SIZE: (i32, i32) = (720, 540);

const NAV: i32 = 200;
const HEADING: i32 = 210;
const STATUS: i32 = 211;
const SOURCE: i32 = 212;
const SECTION: i32 = 213;
const RESULT: i32 = 214;
const KEY_LABEL: i32 = 220;
const KEY: i32 = 230;
/// 以下三組加上該頁第幾張卡片。
const TITLE: i32 = 240;
const HINT: i32 = 245;
const ACTION: i32 = 250;
const SLOTS: i32 = 2;

const SHORTCUTS: [(&str, &str); 6] = [
    ("切換中文和英文", "Shift"),
    ("切換繁體和簡體", "Ctrl + Shift + G"),
    ("切換半形和全形標點", "Shift + 空白鍵"),
    ("叫出話術", "Ctrl + ;"),
    ("編輯話術庫", "Ctrl + Shift + ;"),
    ("換成其他鍵盤", "Win + 空白鍵"),
];

type Saved = std::result::Result<(), String>;
type Outcome = std::result::Result<String, String>;
type Work = Box<dyn FnOnce() -> Outcome + Send + UnwindSafe>;

/// 設定視窗需要的目前狀態與動作。動作都在背景執行緒呼叫，可以慢，也可以自己開對話框。
pub struct Model {
    pub reload: fn() -> std::result::Result<crate::preferences::Preferences, String>,
    pub simplified: bool,
    pub full_width: bool,
    pub auto_select: bool,
    /// 不含 `v` 前綴。
    pub version: String,
    /// 呼叫此視窗的輸入法版本；從開始功能表開啟時為 `None`。
    pub source_version: Option<String>,
    pub save_simplified: fn(bool) -> std::result::Result<(), String>,
    pub save_full_width: fn(bool) -> std::result::Result<(), String>,
    pub save_auto_select: fn(bool) -> std::result::Result<(), String>,
    pub open_library: fn() -> std::result::Result<(), String>,
    /// 回傳要原樣顯示的多行文字；空字串表示沒有程式還在用舊版。
    pub diagnose: fn() -> std::result::Result<String, String>,
    /// 自行處理安裝確認，回傳要顯示的結果。
    pub check_update: fn() -> std::result::Result<String, String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Page {
    General,
    Candidates,
    Library,
    Diagnose,
    About,
}

impl Page {
    const ALL: [Self; 5] = [
        Self::General,
        Self::Candidates,
        Self::Library,
        Self::Diagnose,
        Self::About,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::General => "一般",
            Self::Candidates => "選字",
            Self::Library => "話術庫",
            Self::Diagnose => "診斷",
            Self::About => "關於與更新",
        }
    }

    /// Segoe MDL2 Assets 字元。
    fn icon(self) -> &'static str {
        match self {
            Self::General => "\u{e713}",
            Self::Candidates => "\u{e8d2}",
            Self::Library => "\u{e8bd}",
            Self::Diagnose => "\u{e9d9}",
            Self::About => "\u{e946}",
        }
    }

    fn tasks(self) -> &'static [Task] {
        match self {
            Self::General => &[Task::Simplified, Task::FullWidth],
            Self::Candidates => &[Task::AutoSelect],
            Self::Library => &[Task::Library],
            Self::Diagnose => &[Task::Diagnose],
            Self::About => &[Task::Update],
        }
    }
}

/// 一張卡片上唯一能做的事。
#[derive(Clone, Copy, Debug, PartialEq)]
enum Task {
    Simplified,
    FullWidth,
    AutoSelect,
    Library,
    Diagnose,
    Update,
}

impl Task {
    const COUNT: usize = 6;

    fn page(self) -> Page {
        match self {
            Self::Simplified | Self::FullWidth => Page::General,
            Self::AutoSelect => Page::Candidates,
            Self::Library => Page::Library,
            Self::Diagnose => Page::Diagnose,
            Self::Update => Page::About,
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Self::Simplified => "選字時仍顯示繁體，填進輸入框時才轉成簡體。",
            Self::FullWidth => "半形打出 , . ! ?\n全形打出 ，。！？",
            Self::AutoSelect => {
                "依前後文挑比較合適的字，你自己選過的字優先。關閉後只看哪個詞比較常用。"
            }
            Self::Library => "把常用的回覆存起來。打字時連按兩次分號 ;; 就能叫出來。",
            Self::Diagnose => {
                "更新後，已經開著的程式會繼續用舊版，關掉再打開就會換新。這裡只會列出來，不會關閉任何程式。"
            }
            Self::Update => "檢查時會連上網路。有新版本會先問你，才開始安裝。",
        }
    }

    /// 開關的（關、開）文字；不是開關就沒有。
    fn states(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Simplified | Self::AutoSelect => Some(("關閉", "開啟")),
            Self::FullWidth => Some(("半形", "全形")),
            _ => None,
        }
    }
}

/// 設定卡片下方的訊息。
#[derive(Clone, Debug, Default, PartialEq)]
enum Note {
    #[default]
    Idle,
    Saved,
    Info(String),
    Failed(String),
}

struct App {
    hwnd: Cell<HWND>,
    ready: Cell<bool>,
    model: Model,
    source: RefCell<Option<String>>,
    page: Cell<Page>,
    /// 依 `Task` 排列；只有開關會用到。
    on: Cell<[bool; Task::COUNT]>,
    busy: Cell<[bool; Task::COUNT]>,
    /// 依 `Page` 排列。
    notes: RefCell<[Note; Page::ALL.len()]>,
    report: RefCell<Option<String>>,
    theme: RefCell<Rc<Theme>>,
    layout: RefCell<Layout>,
    keyboard: Cell<bool>,
    hot: Cell<HWND>,
    focus: Cell<HWND>,
    scrollbar: Cell<bool>,
    scroll: Cell<i32>,
    /// 滾輪還沒湊滿一格的餘數。
    wheel: Cell<i32>,
    sender: Sender<(Task, Outcome)>,
    results: Receiver<(Task, Outcome)>,
    /// 關窗後仍要等它們做完，免得設定寫到一半。
    writes: RefCell<Vec<JoinHandle<()>>>,
}

impl App {
    fn new(model: Model) -> Self {
        let (sender, results) = channel();
        let app = Self {
            hwnd: Cell::default(),
            ready: Cell::new(false),
            source: RefCell::new(model.source_version.clone()),
            page: Cell::new(Page::General),
            on: Cell::default(),
            busy: Cell::default(),
            notes: RefCell::default(),
            report: RefCell::default(),
            theme: RefCell::new(Rc::new(Theme::new(Palette::system(), 96))),
            layout: RefCell::default(),
            keyboard: Cell::new(false),
            hot: Cell::default(),
            focus: Cell::default(),
            scrollbar: Cell::new(true),
            scroll: Cell::new(0),
            wheel: Cell::new(0),
            sender,
            results,
            writes: RefCell::default(),
            model,
        };
        app.set_on(Task::Simplified, app.model.simplified);
        app.set_on(Task::FullWidth, app.model.full_width);
        app.set_on(Task::AutoSelect, app.model.auto_select);
        app
    }

    /// 建立隱藏的視窗；呼叫端決定何時顯示。`self` 在視窗存活期間不可移動。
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
                STYLE,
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
        self.select(Page::General);
        self.set_focus(NAV);
        Ok(())
    }

    /// 建立順序就是 Tab 與螢幕閱讀器的順序。
    fn build(&self, instance: HINSTANCE) -> Result<()> {
        // SS_NOPREFIX | SS_EDITCONTROL：「&」照樣顯示，換行方式與 `measure` 一致。
        const LABEL: u32 = 0x80 | 0x2000;
        const OWNER_DRAWN: u32 = 0xd;
        let button = BS_OWNERDRAW as u32 | WS_TABSTOP.0;
        let report = (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32;
        let mut controls = Vec::new();
        for (id, page) in (NAV..).zip(Page::ALL) {
            controls.push((id, w!("BUTTON"), page.name(), button));
        }
        controls.push((HEADING, w!("STATIC"), "", LABEL));
        for slot in 0..SLOTS {
            controls.push((TITLE + slot, w!("STATIC"), "", LABEL));
            controls.push((HINT + slot, w!("STATIC"), "", LABEL));
            controls.push((ACTION + slot, w!("BUTTON"), "", button));
        }
        for (id, text) in [(STATUS, ""), (SOURCE, ""), (SECTION, "快捷鍵")] {
            controls.push((id, w!("STATIC"), text, LABEL));
        }
        for (row, (label, key)) in (0..).zip(SHORTCUTS) {
            controls.push((KEY_LABEL + row, w!("STATIC"), label, LABEL));
            controls.push((KEY + row, w!("STATIC"), key, OWNER_DRAWN));
        }
        controls.push((RESULT, w!("EDIT"), "", report | WS_VSCROLL.0 | WS_TABSTOP.0));
        for (id, class, text, style) in controls {
            unsafe {
                CreateWindowExW(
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
            }
        }
        Ok(())
    }

    // ---- 動作 ----

    fn is_busy(&self, task: Task) -> bool {
        self.busy.get()[task as usize]
    }

    fn set_busy(&self, task: Task, value: bool) {
        let mut all = self.busy.get();
        all[task as usize] = value;
        self.busy.set(all);
    }

    fn is_on(&self, task: Task) -> bool {
        self.on.get()[task as usize]
    }

    fn set_on(&self, task: Task, value: bool) {
        let mut all = self.on.get();
        all[task as usize] = value;
        self.on.set(all);
    }

    fn note(&self, page: Page) -> Note {
        self.notes.borrow()[page as usize].clone()
    }

    fn set_note(&self, page: Page, note: Note) {
        self.notes.borrow_mut()[page as usize] = note;
    }

    /// 目前這一頁，該按鈕負責的事。
    fn task_at(&self, id: i32) -> Option<Task> {
        let slot = usize::try_from(id - ACTION).ok()?;
        self.page.get().tasks().get(slot).copied()
    }

    fn select(&self, page: Page) {
        let old = self.page.replace(page);
        if old != page {
            self.scroll.set(0);
            if self.note(old) == Note::Saved {
                self.set_note(old, Note::Idle);
            }
        }
        // 左側整組只佔一個 Tab 位置，組內用上下鍵移動。
        for (id, each) in (NAV..).zip(Page::ALL) {
            let item = self.item(id);
            let style = unsafe { GetWindowLongPtrW(item, GWL_STYLE) } as u32 & !WS_TABSTOP.0;
            let stop = if each == page { WS_TABSTOP.0 } else { 0 };
            replace_long(item, GWL_STYLE, (style | stop) as isize);
        }
        let unchecked = self.report.borrow().is_none() && self.note(page) == Note::Idle;
        if page == Page::Diagnose && unchecked {
            self.act(Task::Diagnose);
        }
        self.refresh();
        self.redraw();
    }

    /// 在背景執行；同一件事前一次還沒結束就忽略。
    fn act(&self, task: Task) {
        if self.is_busy(task) {
            return;
        }
        self.set_busy(task, true);
        self.set_note(task.page(), Note::Idle);
        let model = &self.model;
        let work: Work = match task {
            Task::Simplified => self.flip(task, model.save_simplified),
            Task::FullWidth => self.flip(task, model.save_full_width),
            Task::AutoSelect => self.flip(task, model.save_auto_select),
            Task::Library => {
                let open = model.open_library;
                Box::new(move || open().map(|_| String::new()))
            }
            Task::Diagnose => Box::new(model.diagnose),
            Task::Update => Box::new(model.check_update),
        };
        let (sender, window) = (self.sender.clone(), self.hwnd.get().0 as isize);
        let worker = std::thread::Builder::new().spawn(move || {
            let result = std::panic::catch_unwind(work)
                .unwrap_or_else(|_| Err("發生沒有預期的問題，請再試一次。".into()));
            let _ = sender.send((task, result));
            let window = HWND(window as *mut c_void);
            unsafe {
                let _ = PostMessageW(Some(window), WM_DONE, WPARAM(0), LPARAM(0));
            }
        });
        match worker {
            Ok(worker) if !matches!(task, Task::Diagnose | Task::Update) => {
                let mut writes = self.writes.borrow_mut();
                writes.retain(|each| !each.is_finished());
                writes.push(worker);
            }
            Ok(_) => {}
            Err(error) => self.finish(task, Err(error.to_string())),
        }
        self.refresh();
        self.redraw();
    }

    /// 畫面先切過去，存檔失敗再由 `finish` 切回來。
    fn flip(&self, task: Task, save: fn(bool) -> Saved) -> Work {
        let value = !self.is_on(task);
        self.set_on(task, value);
        Box::new(move || save(value).map(|_| String::new()))
    }

    fn finish(&self, task: Task, result: Outcome) {
        self.set_busy(task, false);
        let note = match (task, result) {
            (Task::Simplified | Task::FullWidth | Task::AutoSelect, Ok(_)) => Note::Saved,
            (Task::Simplified | Task::FullWidth | Task::AutoSelect, Err(error)) => {
                self.set_on(task, !self.is_on(task));
                Note::Failed(format!(
                    "「{}」沒有儲存成功，已改回原本的設定。\n{error}",
                    self.title(task)
                ))
            }
            (Task::Library, Ok(_)) => Note::Idle,
            (Task::Library, Err(error)) => Note::Failed(format!("打不開話術庫。\n{error}")),
            (Task::Diagnose, Ok(text)) => {
                let text = match text.trim() {
                    "" => "沒有發現還在使用舊版的程式，不用處理。",
                    text => text,
                };
                *self.report.borrow_mut() = Some(text.to_owned());
                Note::Idle
            }
            (Task::Diagnose, Err(error)) => {
                *self.report.borrow_mut() = None;
                Note::Failed(format!("沒有檢查成功，請按「重新整理」再試一次。\n{error}"))
            }
            (Task::Update, Ok(text)) if text.trim().is_empty() => Note::Info("檢查完成。".into()),
            (Task::Update, Ok(text)) => Note::Info(text.trim().to_owned()),
            (Task::Update, Err(error)) => Note::Failed(format!("沒有檢查成功。\n{error}")),
        };
        self.set_note(task.page(), note);
    }

    fn collect(&self) {
        while let Ok((task, result)) = self.results.try_recv() {
            self.finish(task, result);
        }
        self.refresh();
        self.redraw();
    }

    /// 視窗已經開著又從輸入法選單開一次：換成剛讀到的狀態。
    fn update(&self, state: &State) {
        for (task, value) in [
            (Task::Simplified, state.simplified),
            (Task::FullWidth, state.full_width),
            (Task::AutoSelect, state.auto_select),
        ] {
            if !self.is_busy(task) && self.is_on(task) != value {
                self.set_on(task, value);
                self.set_note(task.page(), Note::Idle);
            }
        }
        *self.source.borrow_mut() = state.source.clone();
        self.refresh();
        self.redraw();
    }

    fn command(&self, id: i32, notice: u32) {
        if notice != BN_CLICKED {
            return;
        }
        if let Some(task) = self.task_at(id) {
            self.act(task);
        } else if let Some(row) = nav_row(id) {
            self.select(Page::ALL[row]);
        }
    }

    /// 回傳 true 表示已處理，不再交給控制項。
    fn key(&self, key: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        let focus = unsafe { GetFocus() };
        let id = unsafe { GetDlgCtrlID(focus) };
        self.keyboard.set(true);
        match key {
            VK_TAB if !ctrl => unsafe {
                let from = (!focus.is_invalid()).then_some(focus);
                if let Ok(next) = GetNextDlgTabItem(self.hwnd.get(), from, shift) {
                    let _ = SetFocus(Some(next));
                    self.reveal(GetDlgCtrlID(next));
                }
            },
            VK_UP | VK_DOWN | VK_HOME | VK_END if nav_row(id).is_some() => {
                let (row, last) = (self.page.get() as usize, Page::ALL.len() - 1);
                let row = match key {
                    VK_UP => row.saturating_sub(1),
                    VK_DOWN => (row + 1).min(last),
                    VK_HOME => 0,
                    _ => last,
                };
                self.select(Page::ALL[row]);
                self.set_focus(NAV + row as i32);
            }
            VK_RETURN if self.task_at(id).is_some() => {
                send(focus, BM_CLICK, 0, 0);
            }
            VK_A if ctrl && id == RESULT => {
                send(focus, EM_SETSEL, 0, -1);
            }
            VK_UP if id != RESULT => self.scroll_bar(SB_LINEUP),
            VK_DOWN if id != RESULT => self.scroll_bar(SB_LINEDOWN),
            VK_PRIOR if id != RESULT => self.scroll_bar(SB_PAGEUP),
            VK_NEXT if id != RESULT => self.scroll_bar(SB_PAGEDOWN),
            _ => return false,
        }
        true
    }

    // ---- 畫面 ----

    fn action_text(&self, task: Task) -> &'static str {
        if let Some((off, on)) = task.states() {
            return if self.is_on(task) { on } else { off };
        }
        match (task, self.is_busy(task)) {
            (Task::Library, false) => "開啟話術庫",
            (Task::Library, true) => "正在開啟…",
            (Task::Diagnose, false) => "重新整理",
            (_, false) => "檢查更新",
            (_, true) => "檢查中…",
        }
    }

    fn title(&self, task: Task) -> String {
        match task {
            Task::Simplified => "輸出簡體字".into(),
            Task::FullWidth => "標點符號".into(),
            Task::AutoSelect => "自動選字".into(),
            Task::Library => "常用話術".into(),
            Task::Diagnose => "還在使用舊版的程式".into(),
            Task::Update => format!("句翎注音 {}", self.model.version),
        }
    }

    fn content(&self) -> Content {
        let page = self.page.get();
        let status = match self.note(page) {
            Note::Idle if page == Page::About && self.is_busy(Task::Update) => {
                "正在檢查有沒有新版本，請稍候。".into()
            }
            Note::Idle => String::new(),
            Note::Saved => "✓ 已儲存，回到打字的視窗就會套用。".into(),
            Note::Info(text) | Note::Failed(text) => text,
        };
        let version = &self.model.version;
        let source = match self.source.borrow().as_deref() {
            Some(old) if page == Page::About && old != version => format!(
                "你剛才打字的程式還在用 {old}。先存好工作，把那個程式關掉再打開，就會換成 {version}。"
            ),
            _ => String::new(),
        };
        let result = match &*self.report.borrow() {
            _ if page != Page::Diagnose => None,
            _ if self.is_busy(Task::Diagnose) => Some("正在檢查，請稍候。".into()),
            report => report.clone(),
        };
        let card = |&task: &Task| Card {
            title: self.title(task),
            hint: task.hint().into(),
            action: self.action_text(task).into(),
            toggle: task.states().is_some(),
        };
        Content {
            cards: page.tasks().iter().map(card).collect(),
            status,
            shortcuts: page == Page::General,
            source,
            result,
        }
    }

    /// 依目前狀態更新文字與位置。
    fn refresh(&self) {
        if !self.ready.get() {
            return;
        }
        let content = self.content();
        self.set_text(HEADING, self.page.get().name());
        self.set_text(STATUS, &content.status);
        self.set_text(SOURCE, &content.source);
        for (slot, card) in (0..).zip(&content.cards) {
            self.set_text(TITLE + slot, &card.title);
            self.set_text(HINT + slot, &card.hint);
            // 自繪按鈕沒有開關狀態可讀，所以寫進名稱給螢幕閱讀器念。
            let name = if card.toggle {
                format!("{}，{}", card.title, card.action)
            } else {
                card.action.clone()
            };
            self.set_text(ACTION + slot, &name);
        }
        if let Some(text) = &content.result {
            self.set_text(RESULT, &text.replace("\r\n", "\n").replace('\n', "\r\n"));
        }
        self.arrange(&content, false);
    }

    fn arrange(&self, content: &Content, force: bool) {
        let theme = self.theme();
        let client = self.client();
        let layout = Layout::new(&theme, client, content);
        let bar = SCROLLINFO {
            cbSize: size_of::<SCROLLINFO>() as u32,
            fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
            nMax: layout.height - 1,
            nPage: client.bottom.max(0) as u32,
            nPos: self.scroll.get(),
            ..Default::default()
        };
        let at = unsafe { SetScrollInfo(self.hwnd.get(), SB_VERT, &bar, true) };
        // 捲軸出現或消失會改變可用寬度，要用新的寬度重排。
        if self.client() != client {
            return self.arrange(content, force);
        }
        self.scroll.set(at);
        let layout = layout.scrolled(at);
        if !force && layout == *self.layout.borrow() {
            self.fit_scrollbar();
            return;
        }
        *self.layout.borrow_mut() = layout.clone();
        let focus = unsafe { GetFocus() };
        let mut lost = false;
        for id in control_ids() {
            let item = self.item(id);
            let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOCOPYBITS;
            let (area, flags) = match layout.find(id) {
                Some(area) => (area, flags | SWP_SHOWWINDOW),
                None => {
                    lost |= item == focus;
                    let hide = SWP_HIDEWINDOW | SWP_NOMOVE | SWP_NOSIZE;
                    (RECT::default(), flags | hide)
                }
            };
            unsafe {
                let _ = SetWindowPos(
                    item,
                    None,
                    area.left,
                    area.top,
                    area.right - area.left,
                    area.bottom - area.top,
                    flags,
                );
            }
        }
        if lost {
            self.set_focus(ACTION);
        }
        self.fit_scrollbar();
        self.redraw();
    }

    fn client(&self) -> RECT {
        let mut area = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd.get(), &mut area);
        }
        area
    }

    fn scroll_by(&self, by: i32) {
        self.scroll.set((self.scroll.get() + by).max(0));
        self.arrange(&self.content(), false);
    }

    fn scroll_bar(&self, code: SCROLLBAR_COMMAND) {
        let (line, page) = (dp(48, self.theme().dpi), self.client().bottom);
        self.scroll_by(match code {
            SB_LINEUP => -line,
            SB_LINEDOWN => line,
            SB_PAGEUP => line - page,
            SB_PAGEDOWN => page - line,
            SB_THUMBTRACK | SB_THUMBPOSITION => {
                let mut bar = SCROLLINFO {
                    cbSize: size_of::<SCROLLINFO>() as u32,
                    fMask: SIF_TRACKPOS,
                    ..Default::default()
                };
                unsafe {
                    let _ = GetScrollInfo(self.hwnd.get(), SB_VERT, &mut bar);
                }
                bar.nTrackPos - self.scroll.get()
            }
            _ => return,
        });
    }

    /// 鍵盤移到的按鈕如果被捲到外面，就捲回看得到的位置。
    fn reveal(&self, id: i32) {
        let found = self.layout.borrow().find(id);
        let Some(area) = found.filter(|_| nav_row(id).is_none()) else {
            return;
        };
        let (gap, bottom) = (dp(24, self.theme().dpi), self.client().bottom);
        if area.top < gap {
            self.scroll_by(area.top - gap);
        } else if area.bottom + gap > bottom {
            self.scroll_by(area.bottom + gap - bottom);
        }
    }

    /// EDIT 的捲軸預設永遠佔位；內容放得下時收起來。
    fn fit_scrollbar(&self) {
        let result = self.item(RESULT);
        let mut area = RECT::default();
        send(result, EM_GETRECT, 0, &raw mut area as isize);
        let line = measure(&self.theme().body, "字", 0).cy.max(1);
        let needed = send(result, EM_GETLINECOUNT, 0, 0) as i32 > (area.bottom - area.top) / line;
        if needed != self.scrollbar.replace(needed) {
            unsafe {
                let _ = ShowScrollBar(result, SB_VERT, needed);
            }
        }
    }

    fn restyle(&self, palette: Palette, dpi: i32) {
        let theme = Rc::new(Theme::new(palette, dpi));
        for id in control_ids() {
            let font = match id {
                HEADING => &theme.heading,
                SECTION => &theme.strong,
                id if in_slot(id, TITLE) => &theme.strong,
                id if in_slot(id, HINT) => &theme.small,
                _ => &theme.body,
            };
            send(self.item(id), WM_SETFONT, font.0 .0 as usize, 0);
        }
        // 換字型會重設 EDIT 的左右留白，留白改由版面決定。
        let sides = (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize;
        send(self.item(RESULT), EM_SETMARGINS, sides, 0);
        let dark = BOOL::from(palette.dark);
        let scroll = if palette.dark {
            w!("DarkMode_Explorer")
        } else {
            w!("Explorer")
        };
        unsafe {
            for each in [self.hwnd.get(), self.item(RESULT)] {
                let _ = SetWindowTheme(each, scroll, None);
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
        self.arrange(&self.content(), true);
        drop(old);
    }

    fn theme(&self) -> Rc<Theme> {
        self.theme.borrow().clone()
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

    fn paint(&self, dc: HDC) {
        let theme = self.theme();
        let (p, layout) = (theme.palette, self.layout.borrow().clone());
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
        for &area in &layout.cards {
            canvas.outline(area, d(8), d(1), p.border, p.field);
        }
        if layout.notice.right > layout.notice.left {
            canvas.outline(layout.notice, d(8), d(1), p.border, p.ask);
        }
        let keys = layout.keys;
        let row = (keys.bottom - keys.top) / SHORTCUTS.len() as i32;
        for index in 1..SHORTCUTS.len() as i32 {
            let top = keys.top + index * row;
            canvas.fill(
                RECT {
                    left: keys.left + d(1),
                    top,
                    right: keys.right - d(1),
                    bottom: top + d(1),
                },
                p.border,
            );
        }
        canvas.blit(dc, 0, 0);
    }

    fn draw_item(&self, item: &DRAWITEMSTRUCT) {
        let area = RECT {
            right: item.rcItem.right - item.rcItem.left,
            bottom: item.rcItem.bottom - item.rcItem.top,
            ..Default::default()
        };
        let Some(mut canvas) = Canvas::new(area.right, area.bottom) else {
            return;
        };
        let id = item.CtlID as i32;
        let look = Look {
            hot: has(item, ODS_SELECTED) || self.hot.get() == item.hwndItem,
            ring: has(item, ODS_FOCUS) && self.keyboard.get(),
        };
        if let Some(row) = nav_row(id) {
            self.draw_nav(&mut canvas, area, Page::ALL[row], look);
        } else if let Some(task) = self.task_at(id) {
            if task.states().is_some() {
                self.draw_toggle(&mut canvas, area, task, look);
            } else {
                self.draw_button(&mut canvas, area, task, look);
            }
        } else {
            self.draw_keys(&mut canvas, area, &self.text(id));
        }
        canvas.blit(item.hDC, item.rcItem.left, item.rcItem.top);
    }

    fn draw_nav(&self, canvas: &mut Canvas, area: RECT, page: Page, look: Look) {
        let theme = self.theme();
        let p = theme.palette;
        let d = |v| dp(v, theme.dpi);
        let chosen = self.page.get() == page;
        let (fill, ink, icon) = match (chosen, look.hot) {
            (true, _) => (p.row, p.on_row, p.on_row),
            (_, true) => (p.row_hot, p.text, p.text),
            _ => (p.pane, p.text, p.muted),
        };
        canvas.fill(area, p.pane);
        canvas.round(area, d(6), fill);
        if look.ring {
            canvas.outline(inset(area, d(2)), d(5), d(2), ink, fill);
        }
        let line = DT_VCENTER | DT_SINGLELINE;
        let icon_area = RECT {
            left: d(12),
            right: d(32),
            ..area
        };
        canvas.text(&theme.icon, icon, page.icon(), icon_area, line | DT_CENTER);
        let text = RECT {
            left: d(44),
            right: area.right - d(8),
            ..area
        };
        let font = if chosen { &theme.strong } else { &theme.body };
        canvas.text(font, ink, page.name(), text, line);
    }

    fn draw_button(&self, canvas: &mut Canvas, area: RECT, task: Task, look: Look) {
        let theme = self.theme();
        let p = theme.palette;
        let d = |v| dp(v, theme.dpi);
        let (fill, ink, border) = if self.is_busy(task) {
            (p.back, p.muted, p.border)
        } else if task == Task::Diagnose {
            let fill = if look.hot { p.row_hot } else { p.field };
            (fill, p.text, p.edge)
        } else if look.hot {
            (p.fill_hot, p.on_fill, p.fill_hot)
        } else {
            (p.fill, p.on_fill, p.fill)
        };
        canvas.fill(area, p.field);
        canvas.outline(area, d(6), d(1), border, fill);
        if look.ring {
            canvas.outline(inset(area, d(3)), d(4), d(2), ink, fill);
        }
        let center = DT_CENTER | DT_VCENTER | DT_SINGLELINE;
        canvas.text(&theme.strong, ink, self.action_text(task), area, center);
    }

    /// 同時用文字、位置與顏色表示開關，不只靠顏色。
    fn draw_toggle(&self, canvas: &mut Canvas, area: RECT, task: Task, look: Look) {
        let theme = self.theme();
        let p = theme.palette;
        let d = |v| dp(v, theme.dpi);
        let on = self.is_on(task);
        let under = if look.hot { p.row_hot } else { p.field };
        canvas.fill(area, p.field);
        canvas.round(area, d(6), under);
        if look.ring {
            canvas.outline(area, d(6), d(2), p.text, under);
        }
        let (width, height) = (d(44), d(22));
        let left = area.right - d(layout::TOGGLE_INSET) - width;
        let top = (area.bottom - height) / 2;
        let track = RECT {
            left,
            top,
            right: left + width,
            bottom: top + height,
        };
        let (fill, border, knob) = if on {
            (p.fill, p.fill, p.on_fill)
        } else {
            (p.field, p.edge, p.edge)
        };
        canvas.outline(track, height / 2, d(1), border, fill);
        let size = d(12);
        let gap = (height - size) / 2;
        let x = if on {
            track.right - gap - size
        } else {
            track.left + gap
        };
        let dot = RECT {
            left: x,
            top: top + gap,
            right: x + size,
            bottom: top + gap + size,
        };
        canvas.round(dot, size / 2, knob);
        let text = RECT {
            right: left - d(10),
            ..area
        };
        canvas.text(
            &theme.strong,
            p.text,
            self.action_text(task),
            text,
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
        );
    }

    /// 「Ctrl + Shift + G」畫成一顆顆按鍵，靠右排列。
    fn draw_keys(&self, canvas: &mut Canvas, area: RECT, text: &str) {
        let theme = self.theme();
        let p = theme.palette;
        let d = |v| dp(v, theme.dpi);
        let center = DT_CENTER | DT_VCENTER | DT_SINGLELINE;
        canvas.fill(area, p.field);
        let mut right = area.right;
        for (index, key) in text.rsplit(" + ").enumerate() {
            if index > 0 {
                let plus = RECT {
                    left: right - d(18),
                    right,
                    ..area
                };
                canvas.text(&theme.small, p.muted, "+", plus, center);
                right = plus.left;
            }
            let width = (measure(&theme.small, key, 0).cx + d(16)).max(d(28));
            let cap = RECT {
                left: right - width,
                right,
                ..area
            };
            canvas.outline(cap, d(5), d(1), p.edge, p.back);
            canvas.text(&theme.small, p.text, key, cap, center);
            right = cap.left;
        }
    }

    /// WM_CTLCOLOR*：回傳底色筆刷並設定文字顏色。
    fn color(&self, dc: HDC, control: HWND) -> LRESULT {
        let p = self.theme().palette;
        let (text, back) = match unsafe { GetDlgCtrlID(control) } {
            HEADING | SECTION => (p.text, p.back),
            SOURCE => (p.text, p.ask),
            STATUS => {
                let ink = match self.note(self.page.get()) {
                    Note::Saved => p.ok,
                    Note::Failed(_) => p.danger,
                    _ => p.text,
                };
                (ink, p.back)
            }
            id if in_slot(id, HINT) => (p.muted, p.field),
            _ => (p.text, p.field),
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

    fn set_focus(&self, id: i32) {
        let target = self.item(id);
        self.focus.set(target);
        unsafe {
            let _ = SetFocus(Some(target));
        }
    }

    fn text(&self, id: i32) -> String {
        let hwnd = self.item(id);
        unsafe {
            let mut buffer = vec![0; GetWindowTextLengthW(hwnd) as usize + 1];
            let length = GetWindowTextW(hwnd, &mut buffer) as usize;
            String::from_utf16_lossy(&buffer[..length])
        }
    }

    fn set_text(&self, id: i32, text: &str) {
        if self.text(id) != text {
            unsafe {
                let _ = SetWindowTextW(self.item(id), &HSTRING::from(text));
            }
        }
    }

    // ---- 訊息 ----

    /// 派送前先攔 Tab、方向鍵與滑鼠移入移出。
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
            WM_LBUTTONDOWN => self.keyboard.set(false),
            WM_MOUSEMOVE => self.hover(msg.hwnd),
            WM_MOUSELEAVE => self.hover(HWND::default()),
            _ => {}
        }
        false
    }

    fn hover(&self, hwnd: HWND) {
        let old = self.hot.replace(hwnd);
        if old == hwnd {
            return;
        }
        unsafe {
            for each in [old, hwnd].into_iter().filter(|each| !each.is_invalid()) {
                let id = GetDlgCtrlID(each);
                if in_slot(id, ACTION) || nav_row(id).is_some() {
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
    }

    fn message_proc(&self, hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe {
            match msg {
                WM_DONE => self.collect(),
                WM_COPYDATA => {
                    let data = (l.0 as *const CopyData).as_ref();
                    let Some(state) = data.and_then(State::read) else {
                        return LRESULT(0);
                    };
                    self.update(&state);
                    return LRESULT(1);
                }
                WM_COMMAND => self.command((w.0 & 0xffff) as i32, (w.0 >> 16 & 0xffff) as u32),
                WM_DRAWITEM => {
                    self.draw_item(&*(l.0 as *const DRAWITEMSTRUCT));
                    return LRESULT(1);
                }
                WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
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
                WM_VSCROLL if l.0 == 0 => {
                    self.scroll_bar(SCROLLBAR_COMMAND((w.0 & 0xffff) as i32));
                }
                WM_MOUSEWHEEL => {
                    let turned = self.wheel.get() + (w.0 >> 16 & 0xffff) as i16 as i32;
                    let notch = WHEEL_DELTA as i32;
                    self.wheel.set(turned % notch);
                    self.scroll_by(-(turned / notch) * dp(96, self.theme().dpi));
                }
                WM_SIZE => {
                    if w.0 as u32 != SIZE_MINIMIZED {
                        self.arrange(&self.content(), false);
                    }
                }
                WM_GETMINMAXINFO => {
                    let info = &mut *(l.0 as *mut MINMAXINFO);
                    let work = work_area(hwnd);
                    let size = outer_size(MIN_SIZE, GetDpiForWindow(hwnd));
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
                WM_ACTIVATE if w.0 & 0xffff == 0 => {
                    let focus = GetFocus();
                    if IsChild(hwnd, focus).as_bool() {
                        self.focus.set(focus);
                    }
                }
                WM_ACTIVATE if self.ready.get() => {
                    if let Ok(saved) = (self.model.reload)() {
                        let source = self.source.borrow().clone();
                        self.update(&State {
                            simplified: saved.simplified,
                            full_width: saved.full_width,
                            auto_select: saved.auto_select,
                            source,
                        });
                    }
                }
                WM_SETFOCUS => {
                    let id = GetDlgCtrlID(self.focus.get());
                    let shown = self.layout.borrow().find(id).is_some();
                    self.set_focus(if shown { id } else { ACTION });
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

#[derive(Clone, Copy)]
struct Look {
    hot: bool,
    ring: bool,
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

/// 對應 Win32 COPYDATASTRUCT，避免為一個結構多開整組功能。
#[repr(C)]
struct CopyData {
    kind: usize,
    size: u32,
    data: *const c_void,
}

/// 第二次開啟時交給既有視窗的狀態。
struct State {
    simplified: bool,
    full_width: bool,
    auto_select: bool,
    source: Option<String>,
}

impl State {
    const KIND: usize = 0x4a4c_5331;

    fn bytes(&self) -> Vec<u8> {
        let flags = [self.simplified, self.full_width, self.auto_select].map(u8::from);
        let source = self.source.as_deref().unwrap_or_default();
        flags.into_iter().chain(source.bytes()).collect()
    }

    /// 任何程式都能送這個訊息，所以版本只收短的數字與英文。
    fn read(data: &CopyData) -> Option<Self> {
        if data.kind != Self::KIND || data.data.is_null() || !(3..=35).contains(&data.size) {
            return None;
        }
        let bytes =
            unsafe { std::slice::from_raw_parts(data.data.cast::<u8>(), data.size as usize) };
        let source = std::str::from_utf8(&bytes[3..]).ok()?;
        source
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-+".contains(c))
            .then(|| Self {
                simplified: bytes[0] == 1,
                full_width: bytes[1] == 1,
                auto_select: bytes[2] == 1,
                source: (!source.is_empty()).then(|| source.to_owned()),
            })
    }
}

fn nav_row(id: i32) -> Option<usize> {
    let row = usize::try_from(id - NAV).ok()?;
    (row < Page::ALL.len()).then_some(row)
}

fn in_slot(id: i32, first: i32) -> bool {
    (first..first + SLOTS).contains(&id)
}

fn control_ids() -> impl Iterator<Item = i32> {
    let rows = SHORTCUTS.len() as i32;
    let slots = [TITLE, HINT, ACTION];
    (NAV..NAV + Page::ALL.len() as i32)
        .chain(HEADING..=RESULT)
        .chain(KEY_LABEL..KEY_LABEL + rows)
        .chain(KEY..KEY + rows)
        .chain(slots.into_iter().flat_map(|first| first..first + SLOTS))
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
fn outer_size((width, height): (i32, i32), dpi: u32) -> SIZE {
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

/// 已經開著就把最新狀態交給原本那個視窗，再叫到前面。
fn already_open(model: &Model) -> bool {
    unsafe {
        // 互斥鎖要留到程式結束，由系統回收。
        let mutex = HSTRING::from(format!("Local\\{CLASS}"));
        if CreateMutexW(None, false, &mutex).is_err() || GetLastError() != ERROR_ALREADY_EXISTS {
            return false;
        }
        let class_name = HSTRING::from(CLASS);
        for _ in 0..40 {
            if let Ok(window) = FindWindowW(&class_name, None) {
                let state = State {
                    simplified: model.simplified,
                    full_width: model.full_width,
                    auto_select: model.auto_select,
                    source: model.source_version.clone(),
                }
                .bytes();
                let data = CopyData {
                    kind: State::KIND,
                    size: state.len() as u32,
                    data: state.as_ptr().cast(),
                };
                let _ = SendMessageTimeoutW(
                    window,
                    WM_COPYDATA,
                    WPARAM(0),
                    LPARAM(&raw const data as isize),
                    SMTO_ABORTIFHUNG,
                    1000,
                    None,
                );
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

pub fn run(model: Model) {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    if already_open(&model) {
        return;
    }
    let app = Rc::new(App::new(model));
    let work = work_area(unsafe { GetForegroundWindow() });
    let at = POINT {
        x: work.left,
        y: work.top,
    };
    if app.create(at).is_err() {
        return;
    }
    unsafe {
        let window = app.hwnd.get();
        let size = outer_size(START_SIZE, GetDpiForWindow(window));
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
            }
        }
    }
    for worker in app.writes.take() {
        let _ = worker.join();
    }
}
