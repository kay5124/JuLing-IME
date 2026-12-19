//! 把引擎輸出的多行文字拆成組字、候選、話術與提示，不碰任何 Windows API。

const MAX_LINES: usize = 14;
const MAX_CHARS: usize = 96;
/// 引擎替每個自動候選加上的行首記號。
const PASSIVE: &str = "⇥ ";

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
    pub rows: Vec<Row>,
    pub note: String,
    /// 自動候選：只供參考，尚未進入挑選。
    pub passive: bool,
}

impl View {
    pub fn parse(text: &str) -> Self {
        let mut view = Self::default();
        for (index, line) in text.lines().take(MAX_LINES).enumerate() {
            let line: String = line
                .chars()
                .take(MAX_CHARS)
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect();
            if let Some(title) = line.strip_prefix(PASSIVE) {
                view.passive = true;
                view.rows.push(Row {
                    title: title.trim().into(),
                    ..Default::default()
                });
            } else if let Some(row) = row(&line) {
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
        view
    }

    pub fn is_phrases(&self) -> bool {
        self.rows.iter().any(|row| !row.code.is_empty())
    }

    pub fn is_empty(&self) -> bool {
        self.head.is_empty() && self.hint.is_empty() && self.rows.is_empty() && self.note.is_empty()
    }
}

fn row(line: &str) -> Option<Row> {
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
        Some((code, rest)) if is_code(code) => {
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
        Some((head, hint)) if is_page(hint) || hint == "找不到話術" => {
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
mod tests {
    use super::*;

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
    fn keeps_notice_and_drops_control_characters() {
        let view = View::parse("\n▶ 1. 甲\t乙\n無法讀取簡繁設定");
        assert!(view.head.is_empty());
        assert_eq!(view.rows[0].title, "甲 乙");
        assert_eq!(view.note, "無法讀取簡繁設定");
        assert!(View::parse("").is_empty());
        assert!(View::parse("\n").is_empty());
    }
}
