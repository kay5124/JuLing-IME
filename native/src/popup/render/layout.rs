//! 候選窗版面：直排、橫排或多欄，裝不下的文字折行。

use super::*;
use crate::popup::view::GRID_ROWS;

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
    /// 在 `View::rows` 的位置，多欄放不下時不會從 0 開始。
    pub row: usize,
    pub area: RECT,
    pub lines: Vec<String>,
}

struct Grid {
    items: Vec<Item>,
    first: usize,
    columns: usize,
    cramped: bool,
}

/// 較窄的欄先拿足所需寬度，剩下的由較寬的欄平分。
fn widest_column(widths: &[i32], room: i32) -> i32 {
    let mut widths = widths.to_vec();
    widths.sort_unstable();
    let mut room = room;
    for (index, &width) in widths.iter().enumerate() {
        let share = room / (widths.len() - index) as i32;
        if width > share {
            return share;
        }
        room -= width;
    }
    i32::MAX
}

impl Grid {
    /// `frame` 是每欄除了候選字以外的寬度。
    fn new(
        view: &View,
        memory: &Memory,
        font: &Font,
        dpi: i32,
        inner: i32,
        frame: i32,
        columns: usize,
    ) -> Self {
        let natural: Vec<i32> = view
            .rows
            .chunks(GRID_ROWS)
            .map(|rows| {
                let widths = rows.iter().map(|row| memory.width(font, &row.title));
                widths.max().unwrap_or(0)
            })
            .collect();
        let total = natural.len();
        let selected = view.selected_column().unwrap_or(0);
        let mut columns = columns.clamp(1, total);
        let (first, cap) = loop {
            let first = (selected + 1).saturating_sub(columns);
            let room = inner - columns as i32 * frame;
            let cap = widest_column(&natural[first..first + columns], room);
            if columns == 1 || cap >= dp(MIN_GRID_TEXT, dpi) {
                break (first, cap.max(1));
            }
            columns -= 1;
        };

        let start = first * GRID_ROWS;
        let end = (start + columns * GRID_ROWS).min(view.rows.len());
        let mut items = Vec::with_capacity(end - start);
        let mut left = 0;
        for (column, width) in natural.iter().enumerate().skip(first).take(columns) {
            let right = left + frame + width.min(&cap);
            let rows = column * GRID_ROWS..((column + 1) * GRID_ROWS).min(end);
            items.extend(rows.map(|row| Item {
                row,
                area: RECT {
                    left,
                    right,
                    ..Default::default()
                },
                lines: wrap(memory, font, &view.rows[row].title, cap),
            }));
            left = right;
        }
        let mut top = 0;
        for row in 0..GRID_ROWS {
            let beside = || (row..items.len()).step_by(GRID_ROWS);
            let Some(lines) = beside().map(|index| items[index].lines.len()).max() else {
                break;
            };
            let bottom = top + lines as i32 * dp(LINE, dpi) + dp(ROW_PAD, dpi);
            for index in beside() {
                (items[index].area.top, items[index].area.bottom) = (top, bottom);
            }
            top = bottom;
        }
        Self {
            items,
            first,
            columns,
            cramped: columns < total || cap < i32::MAX,
        }
    }

    fn spread(&self, items: &mut [Item], extra: i32) {
        let shift = |column: usize| extra * column as i32 / self.columns as i32;
        for item in items {
            let column = item.row / GRID_ROWS - self.first;
            item.area.left += shift(column);
            item.area.right += shift(column + 1);
        }
    }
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
    pub columns: usize,
    /// 多欄排列有折行或少放了欄，加寬或減少欄數可能改善。
    pub cramped: bool,
}

impl Layout {
    pub fn new(
        view: &View,
        horizontal: bool,
        memory: &Memory,
        fonts: &Fonts,
        dpi: i32,
        max: i32,
        columns: usize,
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
        let multiple = view.grid && !view.rows.is_empty();
        let horizontal = horizontal && !phrases && !multiple;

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
        let mut grid = multiple.then(|| {
            let frame = 2 * d(INSET) + number;
            Grid::new(view, memory, &fonts.main, dpi, inner, frame, columns)
        });
        if let Some(grid) = &mut grid {
            items = std::mem::take(&mut grid.items);
            used = items.iter().map(|item| item.area.right).max().unwrap_or(0);
            bottom = items.iter().map(|item| item.area.bottom).max().unwrap_or(0);
        }
        let flowing = if multiple { &[] } else { &view.rows[..] };
        for (index, row) in flowing.iter().enumerate() {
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
            items.push(Item {
                row: index,
                area,
                lines,
            });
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
        if let Some(grid) = &grid {
            grid.spread(&mut items, width - 2 * d(PAD) - used);
        } else if !horizontal {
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
            columns: grid.as_ref().map_or(1, |grid| grid.columns),
            cramped: grid.is_some_and(|grid| grid.cramped),
        }
    }
}
