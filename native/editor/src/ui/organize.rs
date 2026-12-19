//! 分類、星號與批次整理：篩選清單、勾選，以及對勾選的話術一次動作。
//!
//! 勾選只會留在看得到的話術上：換搜尋字或篩選後，看不到的一律取消勾選，
//! 所以「刪除」永遠不會動到畫面上沒有的東西。

use super::{paint::*, *};

const UNSORTED: &str = "未分類";
const NEW: &str = "輸入新分類…";
const NAME_LIMIT: usize = 16;
const RESERVED: [&str; 4] = ["全部", "星號", "常用", "待修正"];

/// 分類與星號；空字串是未分類。
pub type Tag = (String, bool);

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Filter {
    #[default]
    All,
    Starred,
    Unsorted,
    Pending,
    Category(String),
}

impl Filter {
    pub fn name(&self) -> &str {
        match self {
            Self::All => "全部話術",
            Self::Starred => "星號",
            Self::Unsorted => UNSORTED,
            Self::Pending => "待修正",
            Self::Category(name) => name,
        }
    }

    /// 待修正的話術還不能分類，所以不混進「未分類」。
    pub fn accepts(&self, entry: &Entry, category: &str, starred: bool) -> bool {
        match self {
            Self::All => true,
            Self::Starred => starred,
            Self::Unsorted => category.is_empty() && !entry.code.is_empty(),
            Self::Pending => entry.code.is_empty(),
            Self::Category(name) => category == name,
        }
    }
}

pub fn category_name(category: &str) -> &str {
    if category.is_empty() {
        UNSORTED
    } else {
        category
    }
}

impl App {
    // ---- 分類 ----

    /// 表單上的分類與星號。
    pub(super) fn tag(&self) -> Tag {
        (self.category_text(CATEGORY), self.starred.get())
    }

    pub(super) fn stored_tag(&self, index: usize) -> Tag {
        match self.store.borrow().as_ref() {
            Some(store) if index < store.entries().len() => {
                (store.category(index).to_owned(), store.starred(index))
            }
            _ => Tag::default(),
        }
    }

    /// 在某個分類裡按新增，就直接放進那個分類。
    pub(super) fn filter_tag(&self) -> Tag {
        match &*self.filter.borrow() {
            Filter::Category(name) => (name.clone(), false),
            Filter::Starred => (String::new(), true),
            _ => Tag::default(),
        }
    }

    fn category_text(&self, id: i32) -> String {
        match self.text(id).trim() {
            UNSORTED | NEW => String::new(),
            name => name.to_owned(),
        }
    }

    pub(super) fn category_problem(&self, id: i32) -> Option<String> {
        let name = self.category_text(id);
        if name.chars().count() > NAME_LIMIT {
            Some(format!("分類名稱最多 {NAME_LIMIT} 個字，請改短一點。"))
        } else if RESERVED.contains(&name.as_str()) {
            Some(format!("「{name}」是句翎使用的名稱，請換一個分類名稱。"))
        } else {
            None
        }
    }

    /// 重新計算可選的篩選與分類；目前篩選的分類已經沒有話術時回到全部。
    pub(super) fn update_filters(&self) {
        let (filters, labels, names) = {
            let store = self.store.borrow();
            let Some(store) = store.as_ref() else {
                return;
            };
            let names = store.categories();
            let count = |filter: &Filter| {
                let entries = store.entries().iter().enumerate();
                entries
                    .filter(|(i, e)| filter.accepts(e, store.category(*i), store.starred(*i)))
                    .count()
            };
            let mut filters = vec![Filter::All, Filter::Starred, Filter::Unsorted];
            if count(&Filter::Pending) > 0 {
                filters.push(Filter::Pending);
            }
            filters.extend(names.iter().cloned().map(Filter::Category));
            let labels: Vec<_> = filters
                .iter()
                .map(|filter| format!("{}（{}）", filter.name(), count(filter)))
                .collect();
            (filters, labels, names)
        };
        let row = filters.iter().position(|f| *f == *self.filter.borrow());
        if row.is_none() {
            *self.filter.borrow_mut() = Filter::All;
        }
        *self.filters.borrow_mut() = filters;
        let was = self.loading.replace(true);
        self.fill_combo(FILTER, &labels);
        send(self.item(FILTER), CB_SETCURSEL, row.unwrap_or(0), 0);
        let choices: Vec<_> = [UNSORTED.to_owned()]
            .into_iter()
            .chain(names)
            .chain([NEW.to_owned()])
            .collect();
        for id in COMBO_EDITS {
            let text = self.text(id);
            if self.fill_combo(id, &choices) {
                self.set_text(id, &text);
            }
        }
        self.loading.set(was);
    }

    /// 內容沒變就不動，避免清掉正在輸入的字。
    fn fill_combo(&self, id: i32, labels: &[String]) -> bool {
        let combo = self.item(id);
        let count = send(combo, CB_GETCOUNT, 0, 0).max(0) as usize;
        let same = count == labels.len()
            && labels
                .iter()
                .enumerate()
                .all(|(row, label)| combo_text(combo, row as isize) == *label);
        if same {
            return false;
        }
        send(combo, CB_RESETCONTENT, 0, 0);
        for label in labels {
            let label = HSTRING::from(label);
            send(combo, CB_ADDSTRING, 0, label.as_ptr() as isize);
        }
        true
    }

    /// 下拉清單展開時先不套用，等使用者選定才換，路過的選項不會清掉勾選。
    pub(super) fn choose_filter(&self) {
        let row = send(self.item(FILTER), CB_GETCURSEL, 0, 0);
        let Some(filter) = self.filters.borrow().get(row as usize).cloned() else {
            return;
        };
        if *self.filter.borrow() != filter {
            *self.filter.borrow_mut() = filter;
            self.conditions_changed();
        }
    }

    pub(super) fn show_all(&self) {
        *self.filter.borrow_mut() = Filter::All;
        self.clear_search();
        self.refresh();
        self.set_focus(SEARCH);
    }

    /// 搜尋或篩選變了：等待中的刪除確認作廢，看不到的取消勾選。
    pub(super) fn conditions_changed(&self) {
        let before = self.ticks.borrow().len();
        self.update_list();
        let lost = before - self.ticks.borrow().len();
        let stale = matches!(
            *self.bar.borrow(),
            Bar::Delete | Bar::DeleteMany | Bar::Done(_)
        );
        if lost > 0 {
            self.set_bar(Bar::Done(format!("{lost} 則看不到了，已取消勾選")));
        } else if stale {
            self.set_bar(Bar::Idle);
        } else {
            self.refresh();
        }
    }

    pub(super) fn picked_category(&self, id: i32) {
        let combo = self.item(id);
        let text = combo_text(combo, send(combo, CB_GETCURSEL, 0, 0));
        if text == NEW {
            // 控制項在通知之後才把選項文字放進欄位，要等它做完再清空。
            unsafe {
                let _ = PostMessageW(
                    Some(self.hwnd.get()),
                    NEW_CATEGORY,
                    WPARAM(id as usize),
                    LPARAM(0),
                );
            }
            return;
        }
        self.loading.set(true);
        self.set_text(id, &text);
        self.loading.set(false);
        self.typed(id);
    }

    pub(super) fn new_category(&self, id: i32) {
        self.loading.set(true);
        self.set_text(id, "");
        self.loading.set(false);
        self.typed(id);
        self.set_focus(id);
    }

    // ---- 勾選 ----

    pub(super) fn batch(&self) -> bool {
        !self.ticks.borrow().is_empty()
    }

    pub(super) fn all_ticked(&self) -> bool {
        self.batch() && self.ticks.borrow().len() == self.view.borrow().len()
    }

    /// 勾選會把右邊換成整理畫面，所以先處理沒存的內容。
    pub(super) fn discard(&self) {
        if self.dirty() {
            self.reopen();
        }
    }

    fn reopen(&self) {
        match self.current.get() {
            Some(index) => self.open(index),
            None => self.draft(None),
        }
    }

    pub(super) fn tick(&self, index: usize) {
        self.discard();
        let Some(row) = self.view.borrow().iter().position(|&i| i == index) else {
            return;
        };
        let entering = !self.batch();
        {
            let mut ticks = self.ticks.borrow_mut();
            if !ticks.remove(&index) {
                ticks.insert(index);
            }
        }
        send(self.item(LIST), LB_SETCURSEL, row, 0);
        self.ticked(entering);
    }

    pub(super) fn tick_all(&self) {
        self.discard();
        let entering = !self.batch();
        *self.ticks.borrow_mut() = self.view.borrow().iter().copied().collect();
        self.ticked(entering);
    }

    pub(super) fn untick(&self) {
        if self.batch() {
            self.ticks.borrow_mut().clear();
            self.ticked(false);
        }
    }

    fn ticked(&self, entering: bool) {
        if entering {
            self.loading.set(true);
            self.set_text(MOVE, "");
            self.loading.set(false);
        }
        *self.bar.borrow_mut() = Bar::Idle;
        self.update_list();
        self.refresh();
        self.set_focus(LIST);
    }

    // ---- 批次動作 ----

    fn ticked_indices(&self) -> Vec<usize> {
        self.ticks.borrow().iter().copied().collect()
    }

    pub(super) fn move_ticked(&self) {
        if self.text(MOVE).trim().is_empty() || self.text(MOVE) == NEW {
            self.set_bar(Bar::Notice("請先選一個分類，或輸入新的分類名稱。".into()));
        } else if let Some(problem) = self.category_problem(MOVE) {
            self.set_bar(Bar::Notice(problem));
        } else {
            let name = self.category_text(MOVE);
            let done = if name.is_empty() {
                "已改成未分類".to_owned()
            } else {
                format!("已移到「{name}」")
            };
            self.organize(Some(&name), None, &done);
        }
    }

    pub(super) fn star_ticked(&self, starred: bool) {
        let done = if starred {
            "已加上星號"
        } else {
            "已取消星號"
        };
        self.organize(None, Some(starred), done);
    }

    fn organize(&self, category: Option<&str>, starred: Option<bool>, done: &str) {
        let indices = self.ticked_indices();
        let pending = indices
            .iter()
            .filter(|&&i| self.entry(i).is_some_and(|e| e.code.is_empty()))
            .count();
        if pending > 0 {
            self.set_bar(Bar::Notice(format!(
                "勾選的有 {pending} 則「待修正」，修好才能分類或標星號。請先取消勾選這幾則。"
            )));
            return;
        }
        let result = match self.store.borrow_mut().as_mut() {
            Some(store) => store.organize(&indices, category, starred),
            None => return,
        };
        if let Err(error) = result {
            self.set_bar(Bar::Failed(format!(
                "沒有整理成功：{error}\n話術和勾選都還在。"
            )));
            return;
        }
        self.ticks.borrow_mut().clear();
        self.update_list();
        self.reopen();
        self.set_bar(Bar::Done(format!("✓ {} 則{done}", indices.len())));
        self.set_focus(LIST);
    }

    pub(super) fn delete_ticked(&self) {
        let indices = self.ticked_indices();
        if indices.is_empty() {
            return;
        }
        let result = match self.store.borrow_mut().as_mut() {
            Some(store) => store.delete_many(&indices),
            None => return,
        };
        if let Err(error) = result {
            self.set_bar(Bar::Failed(format!(
                "沒有刪除成功：{error}\n話術和勾選都還在。"
            )));
            return;
        }
        let shifted = |index: usize| index - indices.iter().filter(|&&i| i < index).count();
        let current = self.current.get();
        self.last.set(shifted(self.last.get()));
        self.ticks.borrow_mut().clear();
        self.current.set(None);
        self.update_list();
        match current {
            Some(index) if self.count() > 0 => {
                let next = shifted(index);
                self.open(if indices.contains(&index) {
                    self.nearest(next)
                } else {
                    next
                });
            }
            _ => self.draft(None),
        }
        self.set_bar(Bar::Done(format!("✓ 已刪除 {} 則", indices.len())));
        self.set_focus(if self.count() == 0 { TITLE } else { LIST });
    }

    /// 刪除後接著開啟的話術，優先選清單上看得到的。
    pub(super) fn nearest(&self, index: usize) -> usize {
        let view = self.view.borrow();
        view.iter()
            .find(|&&i| i >= index)
            .or(view.last())
            .copied()
            .unwrap_or(index.min(self.count().saturating_sub(1)))
    }

    pub(super) fn delete_question(&self) -> String {
        let indices = self.ticked_indices();
        let names: String = indices
            .iter()
            .filter_map(|&i| self.entry(i))
            .take(2)
            .map(|entry| match entry.title.as_str() {
                "" => "「待修正的話術」".to_owned(),
                title => format!("「{}」", clip(title, 12)),
            })
            .collect();
        let more = if indices.len() > 2 { "等，" } else { "，" };
        format!(
            "要刪除{names}{more}共 {} 則話術嗎？刪除前會自動備份。",
            indices.len()
        )
    }

    // ---- 下拉選單的外觀 ----

    /// 控制項的 id；可輸入的下拉選單，焦點實際在它裡面的 EDIT。
    pub(super) fn id_of(&self, hwnd: HWND) -> i32 {
        unsafe {
            let parent = GetParent(hwnd).unwrap_or_default();
            let window = self.hwnd.get();
            let nested = hwnd != window && parent != window && !parent.is_invalid();
            GetDlgCtrlID(if nested { parent } else { hwnd })
        }
    }

    pub(super) fn dropped(&self, id: i32) -> bool {
        COMBOS.contains(&id) && send(self.item(id), CB_GETDROPPEDSTATE, 0, 0) != 0
    }

    pub(super) fn style_combos(&self, theme: &Theme, scroll: PCWSTR) {
        for id in COMBOS {
            let combo = self.item(id);
            let closed = dp(combo_height(id), theme.dpi);
            send(
                combo,
                CB_SETITEMHEIGHT,
                0,
                dp(COMBO_ITEM, theme.dpi) as isize,
            );
            // 收合時的高度＝選取欄高度加系統邊框，先量出邊框再扣掉。
            send(combo, CB_SETITEMHEIGHT, usize::MAX, closed as isize);
            let mut area = RECT::default();
            unsafe {
                let _ = GetWindowRect(combo, &mut area);
            }
            let border = (area.bottom - area.top - closed).max(0);
            send(
                combo,
                CB_SETITEMHEIGHT,
                usize::MAX,
                (closed - border) as isize,
            );
            if let Some(info) = combo_info(combo) {
                unsafe {
                    let _ = SetWindowTheme(info.hwndList, scroll, None);
                }
            }
        }
    }

    /// 系統把輸入欄貼齊上緣，移到框內垂直置中。
    pub(super) fn seat_combos(&self, theme: &Theme) {
        for id in COMBO_EDITS {
            let combo = self.item(id);
            let Some(info) = combo_info(combo) else {
                continue;
            };
            let mut area = RECT::default();
            unsafe {
                let _ = GetClientRect(combo, &mut area);
                let line = measure(&theme.input, "字g", 0).cy;
                let left = dp(12, theme.dpi);
                let _ = SetWindowPos(
                    info.hwndItem,
                    None,
                    left,
                    (area.bottom - line) / 2,
                    (area.right - left - dp(38, theme.dpi)).max(0),
                    line,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    }

    /// 系統在換文字或尺寸時會全選輸入欄，沒有焦點也照樣反白。
    pub(super) fn deselect_combos(&self) {
        let focus = unsafe { GetFocus() };
        for id in COMBO_EDITS {
            if let Some(info) = combo_info(self.item(id)) {
                if info.hwndItem != focus {
                    send(info.hwndItem, EM_SETSEL, 0, 0);
                }
            }
        }
    }

    fn paint_combo(&self, combo: HWND, dc: HDC) {
        let theme = self.theme();
        let p = theme.palette;
        let d = |v| dp(v, theme.dpi);
        let mut area = RECT::default();
        let focus = unsafe {
            let _ = GetClientRect(combo, &mut area);
            let focus = GetFocus();
            focus == combo || IsChild(combo, focus).as_bool()
        };
        let Some(mut canvas) = Canvas::new(area.right, area.bottom) else {
            return;
        };
        let filter = unsafe { GetDlgCtrlID(combo) } == FILTER;
        canvas.fill(area, if filter { p.pane } else { p.back });
        self.frame(&mut canvas, &theme, area, focus, false);
        let center = DT_CENTER | DT_VCENTER | DT_SINGLELINE;
        let arrow = RECT {
            left: area.right - d(38),
            ..area
        };
        canvas.text(&theme.icon, p.muted, "\u{e70d}", arrow, center);
        if filter {
            let narrowed = *self.filter.borrow() != Filter::All;
            let icon = RECT {
                right: d(42),
                ..area
            };
            let ink = if narrowed { p.accent } else { p.muted };
            canvas.text(&theme.icon, ink, "\u{e71c}", icon, center);
            let label = RECT {
                left: d(42),
                right: arrow.left,
                ..area
            };
            canvas.text(
                if narrowed { &theme.strong } else { &theme.body },
                p.text,
                &combo_text(combo, send(combo, CB_GETCURSEL, 0, 0)),
                label,
                DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
        }
        canvas.blit(dc, 0, 0);
    }

    /// 展開後的每一列；收合時的外觀由 `paint_combo` 負責。
    pub(super) fn draw_choice(&self, item: &DRAWITEMSTRUCT) {
        if has(item, ODS_COMBOBOXEDIT) {
            unsafe {
                let _ = InvalidateRect(Some(item.hwndItem), None, false);
            }
            return;
        }
        let theme = self.theme();
        let p = theme.palette;
        let area = RECT {
            right: item.rcItem.right - item.rcItem.left,
            bottom: item.rcItem.bottom - item.rcItem.top,
            ..Default::default()
        };
        let Some(mut canvas) = Canvas::new(area.right, area.bottom) else {
            return;
        };
        let (fill, ink) = if has(item, ODS_SELECTED) {
            (p.row, p.on_row)
        } else {
            (p.field, p.text)
        };
        canvas.fill(area, fill);
        let text = RECT {
            left: dp(12, theme.dpi),
            ..area
        };
        canvas.text(
            &theme.body,
            ink,
            &combo_text(item.hwndItem, item.itemID as i32 as isize),
            text,
            DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
        canvas.blit(item.hDC, item.rcItem.left, item.rcItem.top);
    }

    /// 勾選框：框線與勾用同一組對比色，高對比模式也看得出來。
    pub(super) fn checkbox(
        &self,
        canvas: &mut Canvas,
        area: RECT,
        state: Option<bool>,
        ink: u32,
        under: u32,
    ) {
        let theme = self.theme();
        let d = |v| dp(v, theme.dpi);
        let side = d(20);
        let top = (area.top + area.bottom - side) / 2;
        let square = RECT {
            left: area.left,
            top,
            right: area.left + side,
            bottom: top + side,
        };
        let fill = if state == Some(true) { ink } else { under };
        canvas.outline(square, d(4), d(2).max(1), ink, fill);
        match state {
            Some(true) => canvas.text(
                &theme.icon,
                under,
                "\u{e73e}",
                square,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            ),
            None => canvas.fill(
                RECT {
                    top: top + d(9),
                    bottom: top + d(11),
                    ..inset(square, d(5))
                },
                ink,
            ),
            _ => {}
        }
    }
}

const COMBO_ITEM: i32 = 36;

pub fn combo_height(id: i32) -> i32 {
    if id == FILTER {
        40
    } else {
        44
    }
}

/// 展開的清單最多這麼高，超過就出現捲軸。
pub fn combo_drop(dpi: i32) -> i32 {
    dp(COMBO_ITEM * 9, dpi)
}

pub fn combo_text(combo: HWND, row: isize) -> String {
    if row < 0 {
        return String::new();
    }
    let length = send(combo, CB_GETLBTEXTLEN, row as usize, 0);
    if length < 0 {
        return String::new();
    }
    let mut buffer = vec![0u16; length as usize + 1];
    let copied = send(
        combo,
        CB_GETLBTEXT,
        row as usize,
        buffer.as_mut_ptr() as isize,
    );
    String::from_utf16_lossy(&buffer[..copied.clamp(0, length) as usize])
}

fn combo_info(combo: HWND) -> Option<COMBOBOXINFO> {
    let mut info = COMBOBOXINFO {
        cbSize: size_of::<COMBOBOXINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetComboBoxInfo(combo, &mut info) }.ok()?;
    Some(info)
}

static COMBO_PROC: AtomicIsize = AtomicIsize::new(0);

pub fn adopt_combo(combo: HWND) {
    let old = replace_long(combo, GWLP_WNDPROC, combo_proc as *const () as isize);
    COMBO_PROC.store(old, Ordering::Relaxed);
}

/// 沒有 comctl32 v6 時下拉選單是舊式立體外框，整個自己畫才能配合深色與其他欄位。
extern "system" fn combo_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let original: WNDPROC = std::mem::transmute(COMBO_PROC.load(Ordering::Relaxed));
        let parent = GetParent(hwnd).unwrap_or_default();
        let app = (GetWindowLongPtrW(parent, GWLP_USERDATA) as *const App).as_ref();
        let Some(app) = app.filter(|app| app.ready.get()) else {
            return CallWindowProcW(original, hwnd, msg, w, l);
        };
        match msg {
            WM_ERASEBKGND => return LRESULT(1),
            WM_NCPAINT => return LRESULT(0),
            WM_PAINT => {
                let mut info = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut info);
                app.paint_combo(hwnd, dc);
                let _ = EndPaint(hwnd, &info);
                return LRESULT(0);
            }
            WM_PRINTCLIENT => {
                app.paint_combo(hwnd, HDC(w.0 as *mut c_void));
                return LRESULT(0);
            }
            // 收合時滾輪會默默換掉選項，容易不小心改到分類。
            WM_MOUSEWHEEL if send(hwnd, CB_GETDROPPEDSTATE, 0, 0) == 0 => return LRESULT(0),
            _ => {}
        }
        let result = CallWindowProcW(original, hwnd, msg, w, l);
        if matches!(
            msg,
            WM_SETFOCUS
                | WM_KILLFOCUS
                | WM_COMMAND
                | WM_LBUTTONDOWN
                | WM_LBUTTONUP
                | WM_KEYDOWN
                | WM_ENABLE
                | CB_SETCURSEL
                | CB_SHOWDROPDOWN
        ) {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
        result
    }
}
