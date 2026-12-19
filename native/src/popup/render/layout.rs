//! 候選窗版面：直排或橫排，裝不下的文字折行。

use super::*;

/// 逐字折行，不省略任何字。
fn wrap(memory: &Memory, font: &Font, text: &str, width: i32) -> Vec<String> {
    let mut lines = vec![String::new()];
    for c in text.chars() {
        let line = lines.last_mut().unwrap();
        line.push(c);
        if line.chars().count() > 1 && memory.width(font, line) > width {
            line.pop();
            lines.push(c.to_string());
        }
    }
    lines
}

/// 組字超過行數上限則保留尾端，讓剛打的字一定看得到。
pub fn wrap_head(memory: &Memory, font: &Font, text: &str, width: i32) -> Vec<String> {
    let mut lines = wrap(memory, font, text, width);
    if lines.len() > MAX_HEAD_LINES {
        lines.drain(..lines.len() - MAX_HEAD_LINES);
        lines[0].remove(0);
        lines[0].insert(0, '…');
    }
    lines
}

/// 一個候選；座標相對於候選區左上角。
pub struct Item {
    pub area: RECT,
    pub lines: Vec<String>,
}

pub struct Layout {
    pub head: Vec<String>,
    pub items: Vec<Item>,
    pub note: Vec<String>,
    /// 候選字前的編號寬度。
    pub number: i32,
    pub code: i32,
    pub title: i32,
    pub preview: i32,
    pub rows_height: i32,
    pub size: SIZE,
}

impl Layout {
    pub fn new(
        view: &View,
        horizontal: bool,
        memory: &Memory,
        fonts: &Fonts,
        dpi: i32,
        max: i32,
    ) -> Self {
        let d = |value| dp(value, dpi);
        let widest = |font: &Font, pick: &dyn Fn(&Row) -> &String| {
            let widths = view.rows.iter().map(|row| memory.width(font, pick(row)));
            widths.max().unwrap_or(0)
        };
        let widest_line = |font: &Font, lines: &[String]| {
            let widths = lines.iter().map(|line| memory.width(font, line));
            widths.max().unwrap_or(0)
        };
        let spaced = |width: i32| if width > 0 { width + d(GAP) } else { 0 };
        let phrases = view.is_phrases();
        let horizontal = horizontal && !phrases;

        let inner = max - 2 * d(PAD);
        let content = (inner - 2 * d(INSET)).max(1);
        let hint = spaced(memory.width(&fonts.small, &view.hint));
        let head = if view.head.is_empty() && view.hint.is_empty() {
            Vec::new()
        } else {
            wrap_head(memory, &fonts.main, &view.head, (content - hint).max(1))
        };
        let note = if view.note.is_empty() {
            Vec::new()
        } else {
            wrap(memory, &fonts.small, &view.note, content)
        };

        let preview = spaced(widest(&fonts.small, &|row| &row.preview));
        let code = spaced(widest(&fonts.small, &|row| &row.code).min(d(MAX_CODE)));
        let mut title = widest(&fonts.main, &|row| &row.title);
        if preview > 0 {
            title = title.min(d(MAX_TITLE));
        }
        let number = if view.passive {
            0
        } else if horizontal {
            widest(&fonts.digit, &|row| &row.number) + d(NUMBER_GAP)
        } else {
            d(NUMBER)
        };
        // 自動候選每一列都讓出 ⇥ 的位置，文字才會對齊。
        let lead = if view.passive { d(NUMBER) } else { 0 };
        let pad = d(if view.passive { PASSIVE_PAD } else { ROW_PAD });

        let (mut x, mut y, mut bottom, mut used) = (lead, 0, 0, 0);
        let mut items = Vec::with_capacity(view.rows.len());
        for row in &view.rows {
            let (lines, text) = if phrases {
                (vec![row.title.clone()], code + title + preview)
            } else {
                let room = (content - lead - number).max(1);
                let lines = wrap(memory, &fonts.main, &row.title, room);
                let text = widest_line(&fonts.main, &lines);
                (lines, text)
            };
            let width = 2 * d(INSET) + number + text;
            if !horizontal || (x > lead && x + width > inner) {
                (x, y) = (lead, bottom);
            }
            let area = RECT {
                left: x,
                top: y,
                right: x + width,
                bottom: y + lines.len() as i32 * d(LINE) + pad,
            };
            x = area.right;
            bottom = bottom.max(area.bottom);
            used = used.max(area.right);
            items.push(Item { area, lines });
        }

        let texts = (widest_line(&fonts.main, &head) + hint).max(widest_line(&fonts.small, &note));
        let least = if view.passive || (horizontal && !items.is_empty()) {
            0
        } else {
            d(MIN_WIDTH)
        };
        let width = (used.max(texts + 2 * d(INSET)) + 2 * d(PAD))
            .max(least)
            .min(max);
        if !horizontal {
            for item in &mut items {
                item.area.right = width - 2 * d(PAD);
            }
        }
        let rule = if head.is_empty() || items.is_empty() {
            0
        } else {
            d(RULE)
        };
        let height = 2 * d(PAD) + (head.len() + note.len()) as i32 * d(LINE) + rule + bottom;
        Self {
            head,
            items,
            note,
            number,
            code,
            title,
            preview,
            rows_height: bottom,
            size: SIZE {
                cx: width,
                cy: height,
            },
        }
    }
}
