//! 版面計算：輸入視窗大小與目前內容，輸出每個控制項的位置。

use super::{paint::*, *};

pub const BATCH_NOTE: &str = "只會處理左邊打勾的話術。換搜尋或分類後，看不到的會自動取消勾選。";
pub const MOVE_NOTE: &str = "也可以輸入新名稱；選「未分類」會取消分類。";

pub struct Content {
    pub broken: bool,
    pub draft: bool,
    pub resettable: bool,
    /// 勾選的筆數；大於 0 時右欄是整理畫面。
    pub batch: usize,
    pub filled: bool,
    pub rows: bool,
    pub searching: bool,
    pub message: String,
    pub choices: &'static [&'static str],
}

type Place = Option<RECT>;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Layout {
    pub client: RECT,
    pub pane: RECT,
    pub search_frame: RECT,
    pub title_frame: RECT,
    pub body_frame: RECT,
    pub code_frame: RECT,
    pub foot: RECT,
    /// 沒有話術可列時，也在這塊顯示說明。
    pub list: RECT,
    places: Places,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Places([Place; (LAST - FIRST + 1) as usize]);

impl Default for Places {
    fn default() -> Self {
        Self([None; (LAST - FIRST + 1) as usize])
    }
}

fn rect(left: i32, top: i32, width: i32, height: i32) -> RECT {
    RECT {
        left,
        top,
        right: left + width.max(0),
        bottom: top + height.max(0),
    }
}

impl Layout {
    pub fn new(theme: &Theme, client: RECT, content: &Content) -> Self {
        let d = |v| dp(v, theme.dpi);
        let (width, height) = (client.right, client.bottom);
        let input = measure(&theme.input, "字g", 0).cy;
        let button = |text: &str| measure(&theme.body, text, 0).cx + d(32);
        let mut out = Self {
            client,
            ..Default::default()
        };

        let pane = (width * 38 / 100).clamp(d(300), d(420));
        let edge = d(20);
        out.pane = rect(0, 0, pane, height);
        let list_top = d(if content.filled { 220 } else { 140 });
        out.list = rect(
            d(12),
            list_top,
            pane - d(12) - d(8),
            height - list_top - d(12),
        );

        let left = pane + d(32);
        let right = width - d(32);
        let wide = right - left;
        let choices = content.choices;

        if content.broken {
            let text = measure(&theme.body, &content.message, wide).cy;
            out.put(HEADING, rect(left, d(28), wide, d(36)));
            out.put(STATUS, rect(left, d(80), wide, text));
            let mut x = left;
            for (id, label) in [ASK_A, ASK_B].into_iter().zip(choices) {
                let w = button(label).max(d(112));
                out.put(id, rect(x, d(80) + text + d(24), w, d(48)));
                x += w + d(12);
            }
            return out;
        }

        // 左欄：新增、匯入、匯出、搜尋、篩選、全選、清單。
        let mut file_left = pane - edge;
        for (id, label) in [(EXPORT, "匯出"), (IMPORT, "匯入")] {
            let w = button(label);
            file_left -= w;
            out.put(id, rect(file_left, d(20), w, d(48)));
            file_left -= d(8);
        }
        out.put(ADD, rect(edge, d(20), file_left - edge, d(48)));
        out.search_frame = rect(edge, d(80), pane - edge * 2, d(44));
        let frame = out.search_frame;
        let clear = if content.searching { d(40) } else { d(12) };
        out.put(SEARCH_LABEL, rect(frame.left, frame.top, 0, 0));
        out.put(SEARCH, line_in(frame, d(42), clear, input));
        if content.searching {
            let side = d(32);
            let gap = (d(44) - side) / 2;
            out.put(
                CLEAR,
                rect(frame.right - side - gap, frame.top + gap, side, side),
            );
        }
        if content.filled {
            let top = frame.bottom + d(8);
            let height = d(organize::combo_height(FILTER));
            out.put(FILTER_LABEL, rect(edge, top, 0, 0));
            out.put(FILTER, rect(edge, top, pane - edge * 2, height));
        }
        if content.rows {
            // 與清單列同寬，勾選框才會上下對齊。
            let list = out.list;
            out.put(
                CHECK_ALL,
                rect(list.left, d(178), list.right - list.left, d(38)),
            );
            out.put(LIST, list);
        } else if content.filled {
            let w = button("顯示全部話術");
            out.put(SHOW_ALL, rect(edge, list_top + d(72), w, d(44)));
        }

        // 右欄標題列；無框按鈕往右多讓出內距，文字才會對齊欄位右緣。
        let mut head_right = right + d(12);
        let batch = content.batch > 0;
        if batch {
            let w = measure(&theme.body, "取消勾選", 0).cx + d(24);
            out.put(UNTICK, rect(head_right - w, d(26), w, d(40)));
            head_right -= w + d(4);
        } else if !content.draft {
            for (id, label) in [(DELETE, "刪除"), (COPY, "複製成新話術")] {
                let w = measure(&theme.body, label, 0).cx + d(24);
                out.put(id, rect(head_right - w, d(26), w, d(40)));
                head_right -= w + d(4);
            }
        }
        let line = measure(&theme.heading, "字", 0).cy;
        let heading_top = d(26) + (d(40) - line) / 2;
        out.put(
            HEADING,
            rect(left, heading_top, head_right - left - d(8), line),
        );

        // 右下角：平常一列，提問時多一列說明。
        let tall = d(48);
        let asking = !choices.is_empty();
        let text = measure(&theme.body, &content.message, wide).cy;
        let foot = d(16) + tall + d(20) + if asking { text + d(14) } else { 0 };
        out.foot = rect(pane, height - foot, width - pane, foot);
        let row = height - d(20) - tall;
        let mut x = right;
        if asking {
            out.put(STATUS, rect(left, out.foot.top + d(16), wide, text));
            for (id, label) in [ASK_A, ASK_B, ASK_C].into_iter().zip(choices) {
                let w = button(label).max(d(96));
                x -= w;
                out.put(id, rect(x, row, w, tall));
                x -= d(12);
            }
        } else if batch {
            let line = measure(&theme.body, "字", 0).cy;
            out.put(STATUS, rect(left, row + (tall - line) / 2, wide, line));
        } else {
            let w = d(136);
            x -= w;
            out.put(SAVE, rect(x, row, w, tall));
            if content.resettable {
                let w = button("取消新增");
                x -= w + d(12);
                out.put(RESET, rect(x, row, w, tall));
            }
            let line = measure(&theme.body, "字", 0).cy;
            out.put(
                STATUS,
                rect(left, row + (tall - line) / 2, x - d(12) - left, line),
            );
        }

        let label = measure(&theme.strong, "字", 0).cy;
        if batch {
            let note = |text: &str| measure(&theme.small, text, wide).cy;
            let field = d(organize::combo_height(MOVE));
            let mut y = d(78);
            out.put(BATCH_HINT, rect(left, y, wide, note(BATCH_NOTE)));
            y += note(BATCH_NOTE) + d(22);
            out.put(MOVE_LABEL, rect(left, y, wide, label));
            y += label + d(8);
            let go = button("移動").max(d(96));
            let pick = (wide - go - d(12)).min(d(320));
            out.put(MOVE, rect(left, y, pick, field));
            out.put(MOVE_GO, rect(left + pick + d(12), y, go, field));
            y += field + d(8);
            out.put(MOVE_HINT, rect(left, y, wide, note(MOVE_NOTE)));
            y += note(MOVE_NOTE) + d(22);
            let star = button("加上星號") + d(24);
            out.put(STAR_ON, rect(left, y, star, field));
            out.put(STAR_OFF, rect(left + star + d(12), y, star, field));
            y += field + d(22);
            let w = button(&format!("刪除這 {} 則", content.batch));
            out.put(DELETE_MANY, rect(left, y, w, field));
            return out;
        }

        // 欄位。
        let mut y = d(84);
        let mut caption = |name: i32, error: i32, y: i32| {
            let text = if name == TITLE_LABEL {
                "標題"
            } else {
                "回覆內容"
            };
            let w = measure(&theme.strong, text, 0).cx;
            out.put(name, rect(left, y, w, label));
            let gap = w + d(14);
            out.put(error, rect(left + gap, y, wide - gap, label));
        };
        caption(TITLE_LABEL, TITLE_ERROR, y);
        let title_top = y + label + d(8);
        y = title_top + d(46) + d(20);
        caption(BODY_LABEL, BODY_ERROR, y);
        let body_top = y + label + d(8);
        let code_top = out.foot.top - d(38) - if asking { d(16) } else { d(4) };
        let pick_height = d(organize::combo_height(CATEGORY));
        let category_top = code_top - d(10) - pick_height;
        out.title_frame = rect(left, title_top, wide, d(46));
        out.body_frame = rect(
            left,
            body_top,
            wide,
            (category_top - d(14) - body_top).max(d(60)),
        );
        out.put(TITLE, line_in(out.title_frame, d(12), d(12), input));
        let body = out.body_frame;
        out.put(
            BODY,
            RECT {
                left: body.left + d(12),
                top: body.top + d(10),
                right: body.right - d(4),
                bottom: body.bottom - d(8),
            },
        );

        // 分類與代碼放最下面、字較小，不填也能存。
        let small = measure(&theme.small, "字", 0).cy;
        let name = measure(&theme.small, "快捷代碼", 0).cx;
        let field = left + name + d(12);
        let star = button("已標星號") + d(24);
        let pick = (right - field - d(12) - star).min(d(280));
        out.put(
            CATEGORY_LABEL,
            rect(left, category_top + (pick_height - small) / 2, name, small),
        );
        out.put(CATEGORY, rect(field, category_top, pick, pick_height));
        out.put(
            STAR,
            rect(field + pick + d(12), category_top, star, pick_height),
        );
        out.code_frame = rect(left + name + d(12), code_top, d(150), d(38));
        let code = out.code_frame;
        let small_top = code_top + (d(38) - small) / 2;
        out.put(CODE_LABEL, rect(left, small_top, name, small));
        out.put(CODE, line_in(code, d(10), d(10), input));
        let hint = code.right + d(12);
        out.put(CODE_HINT, rect(hint, small_top, right - hint, small));
        out
    }

    fn put(&mut self, id: i32, area: RECT) {
        self.places.0[(id - FIRST) as usize] = Some(area);
    }

    pub fn controls(&self) -> Vec<(i32, Place)> {
        (FIRST..).zip(self.places.0).collect()
    }

    /// 點在外框留白處也算點到欄位。
    pub fn field_at(&self, at: POINT) -> Option<i32> {
        [
            (SEARCH, self.search_frame),
            (TITLE, self.title_frame),
            (BODY, self.body_frame),
            (CODE, self.code_frame),
        ]
        .into_iter()
        .find(|(_, area)| unsafe { PtInRect(area, at) }.as_bool())
        .map(|(id, _)| id)
    }
}

/// 單行欄位在外框內垂直置中。
fn line_in(frame: RECT, before: i32, after: i32, line: i32) -> RECT {
    let top = frame.top + (frame.bottom - frame.top - line) / 2;
    RECT {
        left: frame.left + before,
        top,
        right: frame.right - after,
        bottom: top + line,
    }
}
