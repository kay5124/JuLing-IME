//! 把引擎輸出的多行文字拆成組字、候選、話術與提示，不碰任何 Windows API。

const MAX_LINES: usize = 14;
const MAX_CHARS: usize = 96;
/// 引擎替每個自動候選加上的行首記號。
const PASSIVE: &str = "⇥ ";
/// 引擎展開多組候選時，在第一個候選前加上的一整行。
const GRID: &str = "\u{1e}GRID";
const NO_PHRASE: &str = "找不到話術";
pub const GROUP_LEN: usize = 9;
pub const MAX_GROUPS: usize = 3;

#[derive(Debug, Default, PartialEq)]
pub struct Row {
    pub selected: bool,
    pub number: String,
    pub code: String,
    pub title: String,
    pub preview: String,
}

#[derive(Debug, Default, PartialEq)]
pub struct View {
    pub head: String,
    pub hint: String,
    /// 全半形與大小寫；話術清單固定留空。
    pub status: String,
    pub rows: Vec<Row>,
    pub note: String,
    /// 自動候選：只供參考，尚未進入挑選。
    pub passive: bool,
    /// 每 `GROUP_LEN` 個候選一組：直排時一組一欄，橫排時一組一列。
    pub grid: bool,
}

impl View {
    pub fn with_status(text: &str, status: &str) -> Self {
        let mut view = Self::parse(text);
        if !view.is_phrases() {
            view.status = clean(status).trim().into();
        }
        view
    }

    pub fn parse(text: &str) -> Self {
        let mut view = Self::default();
        let mut limit = MAX_LINES;
        for (index, line) in text.lines().enumerate() {
            if index >= limit {
                break;
            }
            if line == GRID && view.rows.is_empty() {
                view.grid = true;
                limit = MAX_LINES + GROUP_LEN * (MAX_GROUPS - 1) + 1;
                continue;
            }
            let line = clean(line);
            if let Some(title) = line.strip_prefix(PASSIVE) {
                view.passive = true;
                view.rows.push(Row {
                    title: title.trim().into(),
                    ..Default::default()
                });
            } else if let Some(row) = row(&line, view.grid) {
                view.rows.push(row);
            } else if index == 0 {
                (view.head, view.hint) = head(&line);
            } else if !line.trim().is_empty() {
                if !view.note.is_empty() {
                    view.note.push(' ');
                }
                view.note.push_str(line.trim());
            }
        }
        if view.grid {
            view.number_selected_group();
        }
        view
    }

    fn number_selected_group(&mut self) {
        self.rows.truncate(GROUP_LEN * MAX_GROUPS);
        let selected = self.selected_group();
        for (index, row) in self.rows.iter_mut().enumerate() {
            row.number = if Some(index / GROUP_LEN) == selected {
                (index % GROUP_LEN + 1).to_string()
            } else {
                String::new()
            };
        }
    }

    pub fn selected_group(&self) -> Option<usize> {
        let selected = self.rows.iter().position(|row| row.selected);
        selected.map(|index| index / GROUP_LEN)
    }

    pub fn is_phrases(&self) -> bool {
        self.hint == NO_PHRASE || self.rows.iter().any(|row| !row.code.is_empty())
    }

    /// 頁碼與輸入狀態排在同一行。
    pub fn aside(&self) -> String {
        if self.hint.is_empty() || self.status.is_empty() {
            format!("{}{}", self.hint, self.status)
        } else {
            format!("{}　{}", self.hint, self.status)
        }
    }

    pub fn is_empty(&self) -> bool {
        self.head.is_empty()
            && self.hint.is_empty()
            && self.status.is_empty()
            && self.rows.is_empty()
            && self.note.is_empty()
    }
}

fn clean(line: &str) -> String {
    line.chars()
        .take(MAX_CHARS)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

fn row(line: &str, grid: bool) -> Option<Row> {
    let (selected, rest) = match line.strip_prefix("▶ ") {
        Some(rest) => (true, rest),
        None => (false, line.strip_prefix("  ")?),
    };
    let (number, label) = rest.split_once(". ")?;
    if !digits(number) {
        return None;
    }
    let (code, title, preview) = match label.split_once(" · ") {
        // 只有話術代碼允許的字元才算話術，避免把一般候選字拆開。
        Some((code, rest)) if !grid && is_code(code) => {
            let (title, preview) = rest.split_once("  ").unwrap_or((rest, ""));
            (code, title, preview)
        }
        _ => ("", label, ""),
    };
    Some(Row {
        selected,
        number: number.into(),
        code: code.into(),
        title: title.trim().into(),
        preview: preview.trim().into(),
    })
}

fn head(line: &str) -> (String, String) {
    match line.rsplit_once("  ") {
        Some((head, hint)) if is_page(hint) || hint == NO_PHRASE => {
            (head.trim().into(), hint.into())
        }
        _ => (line.trim().into(), String::new()),
    }
}

fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

fn is_page(text: &str) -> bool {
    text.split_once('/')
        .is_some_and(|(page, total)| digits(page) && digits(total))
}

fn is_code(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || matches!(b, b'_' | b'-'))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// 引擎展開多欄時送出的文字。
    pub fn grid_text(head: &str, count: usize, selected: usize) -> String {
        let mut text = format!("{head}\n\u{1e}GRID");
        for index in 0..count {
            let mark = if index == selected { "▶" } else { " " };
            text += &format!("\n{mark} {}. 字{index}", index % 9 + 1);
        }
        text
    }

    #[test]
    fn splits_composition_and_candidates() {
        let view = View::parse("句翎ㄓㄨ\n  1. 住\n▶ 2. 注\n  3. 1. 主");
        assert_eq!(view.head, "句翎ㄓㄨ");
        assert_eq!(
            view.rows.iter().map(|r| r.selected).collect::<Vec<_>>(),
            [false, true, false]
        );
        assert_eq!(view.rows[1].number, "2");
        assert_eq!(view.rows[1].title, "注");
        assert_eq!(view.rows[2].title, "1. 主");
    }

    #[test]
    fn splits_phrase_columns_and_page() {
        let starred = View::parse("← 全部 →\n▶ 1. wait · ★ 稍候  請稍候");
        assert_eq!(starred.rows[0].code, "wait");
        assert_eq!(starred.rows[0].title, "★ 稍候");
        assert_eq!(starred.rows[0].preview, "請稍候");
        let view = View::parse("hello  2/3\n▶ 1. hi-a · 問候  您好 ↵ 很高興…");
        assert_eq!((view.head.as_str(), view.hint.as_str()), ("hello", "2/3"));
        let row = &view.rows[0];
        assert_eq!(
            (row.code.as_str(), row.title.as_str(), row.preview.as_str()),
            ("hi-a", "問候", "您好 ↵ 很高興…")
        );
        let none = View::parse("xyz  找不到話術");
        assert_eq!(
            (none.head.as_str(), none.hint.as_str()),
            ("xyz", "找不到話術")
        );
    }

    #[test]
    fn ordinary_text_is_not_mistaken_for_a_phrase() {
        let view = View::parse("a  b\n  1. 瑪麗 · 居禮");
        assert_eq!((view.head.as_str(), view.hint.as_str()), ("a  b", ""));
        assert_eq!(view.rows[0].title, "瑪麗 · 居禮");
        assert!(view.rows[0].code.is_empty());
    }

    #[test]
    fn passive_candidates_are_rows_without_numbers() {
        let view = View::parse("⇥ 妳好\n⇥ 你好嗎\n⇥ 1. ab · 丙");
        assert!(view.passive && !view.is_phrases());
        assert!(view.head.is_empty() && view.note.is_empty());
        let titles: Vec<_> = view.rows.iter().map(|r| r.title.as_str()).collect();
        assert_eq!(titles, ["妳好", "你好嗎", "1. ab · 丙"]);
        assert!(view.rows.iter().all(|r| !r.selected && r.number.is_empty()));
    }

    #[test]
    fn passive_candidates_keep_the_composition_and_notice() {
        let view = View::parse("你ㄏㄠ\n⇥ 妳好\n無法讀取預測設定");
        assert_eq!((view.head.as_str(), view.rows.len()), ("你ㄏㄠ", 1));
        assert_eq!(view.note, "無法讀取預測設定");
        assert!(!View::parse("ㄏㄠ\n▶ 1. 好").passive);
    }

    #[test]
    fn grid_keeps_every_column_and_numbers_only_the_selected_one() {
        let text = grid_text("今天ㄊ  1/2", 27, 12) + "\n無法儲存設定";
        let view = View::parse(&text);
        assert_eq!((view.head.as_str(), view.hint.as_str()), ("今天ㄊ", "1/2"));
        assert_eq!(view.note, "無法儲存設定");
        assert_eq!(view.rows.len(), 27);
        assert_eq!(view.rows.iter().position(|row| row.selected), Some(12));
        for (index, row) in view.rows.iter().enumerate() {
            let number = if index / 9 == 1 {
                (index % 9 + 1).to_string()
            } else {
                String::new()
            };
            assert_eq!((&row.number, &row.title), (&number, &format!("字{index}")));
        }
    }

    #[test]
    fn grid_marker_works_without_a_composition_line() {
        for prefix in ["", "\n"] {
            let view = View::parse(&format!("{prefix}\u{1e}GRID\n▶ 1. 瑪麗\n  2. ab · 丙"));
            assert!(view.head.is_empty() && view.note.is_empty());
            assert!(!view.is_phrases());
            assert_eq!(view.rows[1].title, "ab · 丙");
        }
    }

    #[test]
    fn text_without_a_whole_marker_line_keeps_the_old_limit() {
        let text = grid_text("甲", 27, 0);
        for other in ["GRID", "\u{1e}GRID ", "\u{1e}"] {
            let view = View::parse(&text.replace("\u{1e}GRID", other));
            assert_eq!(view.rows.len(), MAX_LINES - 2);
            assert!(view.rows.iter().all(|row| !row.number.is_empty()));
        }
    }

    #[test]
    fn status_joins_every_list_except_phrases() {
        let status = "半形 · 大寫";
        for text in [
            "",
            "ㄓ",
            "ㄓ\n▶ 1. 之",
            "▶ 1. 之\n  2. 隻",
            "⇥ 妳好\n⇥ 你好嗎",
            "ㄏㄠ\n⇥ 好",
            "無法讀取預測設定",
            &grid_text("", 27, 12),
        ] {
            let view = View::with_status(text, status);
            assert_eq!(view.aside(), status, "{text:?}");
            assert_eq!(view.rows, View::parse(text).rows);
        }
        let paged = View::with_status("今天ㄊ  1/2\n▶ 1. 他", status);
        assert_eq!(paged.aside(), "1/2　半形 · 大寫");
        for (text, hint) in [
            ("hello  2/3\n▶ 1. hi-a · 問候  您好", "2/3"),
            ("← 全部 →\n▶ 1. wait · ★ 稍候  請稍候", ""),
            ("xyz  找不到話術", "找不到話術"),
        ] {
            let view = View::with_status(text, status);
            assert_eq!(view, View::parse(text));
            assert_eq!(view.aside(), hint);
        }
    }

    #[test]
    fn status_alone_is_worth_showing_but_blank_is_not() {
        assert!(!View::with_status("", "半形").is_empty());
        for blank in ["", " ", "\n"] {
            assert!(View::with_status("", blank).is_empty());
            assert!(View::with_status("\n", blank).is_empty());
        }
    }

    #[test]
    fn keeps_notice_and_drops_control_characters() {
        let view = View::parse("\n▶ 1. 甲\t乙\n無法讀取簡繁設定");
        assert!(view.head.is_empty());
        assert_eq!(view.rows[0].title, "甲 乙");
        assert_eq!(view.note, "無法讀取簡繁設定");
        assert!(View::parse("").is_empty());
        assert!(View::parse("\n").is_empty());
    }
}
