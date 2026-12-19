//! 純座標計算，不碰視窗，方便測試各種尺寸與縮放。

use super::{
    paint::{dp, inset, measure, Theme},
    Page, ACTION, HEADING, HINT, KEY, KEY_LABEL, NAV, RESULT, SECTION, SHORTCUTS, SOURCE, STATUS,
    TITLE,
};
use windows::Win32::Foundation::RECT;

/// 開關圖形右緣到可按範圍右緣的距離。
pub const TOGGLE_INSET: i32 = 12;

pub struct Card {
    pub title: String,
    pub hint: String,
    pub action: String,
    pub toggle: bool,
}

/// 右側要排進去的文字；空字串表示這一頁沒有該項。
#[derive(Default)]
pub struct Content {
    pub cards: Vec<Card>,
    pub status: String,
    pub shortcuts: bool,
    pub source: String,
    pub result: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub client: RECT,
    pub pane: RECT,
    /// 有底色與外框的區塊。
    pub cards: Vec<RECT>,
    pub keys: RECT,
    pub notice: RECT,
    /// 右側內容的全高，比視窗高就要能捲動。
    pub height: i32,
    /// 只列這一頁看得到的控制項。
    pub controls: Vec<(i32, RECT)>,
}

impl Layout {
    pub fn new(theme: &Theme, client: RECT, content: &Content) -> Self {
        let d = |value| dp(value, theme.dpi);
        let area = |left, top, width: i32, height: i32| RECT {
            left,
            top,
            right: left + width.max(0),
            bottom: top + height.max(0),
        };
        let pane = RECT {
            right: d(212),
            ..client
        };
        let mut layout = Self {
            client,
            pane,
            ..Self::default()
        };
        for (row, id) in (NAV..).take(Page::ALL.len()).enumerate() {
            let top = d(16) + row as i32 * d(44);
            layout.controls.push((id, area(d(8), top, d(196), d(40))));
        }
        let controls = &mut layout.controls;

        let left = pane.right + d(32);
        let width = (client.right - d(32) - left).min(d(760));
        let pad = d(20);
        controls.push((HEADING, area(left, d(24), width, d(36))));
        let mut top = d(76);

        let mut toggles = false;
        for (slot, each) in (0..).zip(&content.cards) {
            toggles |= each.toggle;
            let action = if each.toggle {
                d(116)
            } else {
                (measure(&theme.strong, &each.action, 0).cx + d(40)).max(d(120))
            };
            let words = width - 2 * pad - action - d(24);
            let hint = measure(&theme.small, &each.hint, words).cy;
            let height = (d(16 + 26 + 4 + 16) + hint).max(d(80));
            let card = area(left, top, width, height);
            let text = top + (height - d(26 + 4) - hint) / 2;
            controls.push((TITLE + slot, area(left + pad, text, words, d(26))));
            controls.push((HINT + slot, area(left + pad, text + d(30), words, hint)));
            // 開關的可按範圍比圖形大一圈，外推後圖形才會跟其他按鈕的右緣對齊。
            let outset = if each.toggle { d(TOGGLE_INSET) } else { 0 };
            controls.push((
                ACTION + slot,
                area(
                    card.right - pad - action + outset,
                    top + (height - d(40)) / 2,
                    action,
                    d(40),
                ),
            ));
            layout.cards.push(card);
            top = card.bottom + d(8);
        }

        top += d(2);
        // 開關頁永遠留一行給結果，按下去時下面的內容才不會跳動。
        if toggles || !content.status.is_empty() {
            let height = measure(&theme.body, &content.status, width).cy;
            if !content.status.is_empty() {
                controls.push((STATUS, area(left, top, width, height)));
            }
            top += height + d(18);
        } else {
            top += d(6);
        }

        if !content.source.is_empty() {
            let words = width - 2 * pad;
            let height = measure(&theme.body, &content.source, words).cy;
            layout.notice = area(left, top, width, height + d(32));
            controls.push((SOURCE, area(left + pad, top + d(16), words, height)));
            top = layout.notice.bottom + d(16);
        }

        if content.shortcuts {
            controls.push((SECTION, area(left, top, width, d(26))));
            top += d(34);
            let (row, count) = (d(40), SHORTCUTS.len() as i32);
            layout.keys = area(left, top, width, row * count);
            let keys = d(190);
            let line = measure(&theme.body, "字", 0).cy;
            for index in 0..count {
                let at = top + index * row;
                let words = width - 2 * pad - keys;
                let label = area(left + pad, at + (row - line) / 2, words, line);
                let key = area(
                    left + width - pad - keys,
                    at + (row - d(28)) / 2,
                    keys,
                    d(28),
                );
                controls.push((KEY_LABEL + index, label));
                controls.push((KEY + index, key));
            }
            layout.cards.push(layout.keys);
            top = layout.keys.bottom + d(16);
        }

        if let Some(text) = &content.result {
            let room = (client.bottom - d(24) - top).max(d(120));
            let need = measure(&theme.body, text, width - 2 * pad).cy + d(48);
            let frame = area(left, top, width, need.clamp(d(96), room));
            let mut inner = inset(frame, d(14));
            (inner.left, inner.right) = (left + pad, frame.right - d(6));
            controls.push((RESULT, inner));
            layout.cards.push(frame);
            top = frame.bottom + d(16);
        }
        layout.height = top + d(8);
        layout
    }

    /// 往下捲 `by`；左側分類固定不動。
    pub fn scrolled(mut self, by: i32) -> Self {
        let right = self.controls.iter_mut().skip(Page::ALL.len());
        for area in right
            .map(|(_, area)| area)
            .chain(&mut self.cards)
            .chain([&mut self.keys, &mut self.notice])
        {
            area.top -= by;
            area.bottom -= by;
        }
        self
    }

    pub fn find(&self, id: i32) -> Option<RECT> {
        self.controls
            .iter()
            .find_map(|&(each, area)| (each == id).then_some(area))
    }
}
