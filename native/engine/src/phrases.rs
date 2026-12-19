use std::{cell::OnceCell, collections::BTreeSet, io, path::Path};

use crate::{
    candidates::{self, Move, PAGE_SIZE},
    conversion, dictionary, storage,
};

struct Phrase {
    code: String,
    title: String,
    text: String,
    sounds: OnceCell<String>,
}

pub struct Picker {
    entries: Vec<Phrase>,
    matches: Vec<usize>,
    query: String,
    pub zhuyin: bool,
    cursor: usize,
}

impl Picker {
    pub fn open(dir: &Path, simplified: bool) -> Result<Self, String> {
        let text = storage::read_phrases(dir).map_err(|error| {
            if error.kind() == io::ErrorKind::InvalidData {
                error.to_string()
            } else {
                "無法讀取小麥話術庫".into()
            }
        })?;
        let mut codes = BTreeSet::new();
        let mut entries = Vec::new();
        for (index, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
            if line.trim().is_empty() || line.trim_start().starts_with('#') {
                continue;
            }
            let mut parts = line.splitn(3, '|');
            let code = parts.next().unwrap_or_default().trim().to_ascii_lowercase();
            let title = parts.next().unwrap_or_default().trim();
            let text = parts.next().unwrap_or_default();
            if code.is_empty()
                || !code.bytes().all(is_code_key)
                || title.is_empty()
                || text.trim().is_empty()
                || !codes.insert(code.clone())
            {
                return Err(format!("話術庫第 {} 行格式錯誤或代碼重複", index + 1));
            }
            entries.push(Phrase {
                code,
                title: title.to_owned(),
                text: text.replace("\\n", "\n"),
                sounds: OnceCell::new(),
            });
        }
        if entries.is_empty() {
            return Err("話術庫是空的，請從選單編輯".to_owned());
        }
        let mut picker = Self {
            entries,
            matches: Vec::new(),
            query: String::new(),
            zhuyin: false,
            cursor: 0,
        };
        picker.search(simplified);
        Ok(picker)
    }

    pub fn switch_query(&mut self, simplified: bool) {
        self.zhuyin = !self.zhuyin;
        self.query.clear();
        self.search(simplified);
    }

    pub fn push(&mut self, ch: char, simplified: bool) {
        self.query.push(ch);
        self.search(simplified);
    }

    pub fn backspace(&mut self, simplified: bool) -> bool {
        let changed = self.query.pop().is_some();
        if changed {
            self.search(simplified);
        }
        changed
    }

    pub fn search(&mut self, simplified: bool) {
        self.cursor = 0;
        self.matches.clear();
        for (index, entry) in self.entries.iter().enumerate() {
            if self.query.is_empty() {
                self.matches.push(index);
            } else if self.zhuyin {
                let sounds = entry.sounds.get_or_init(|| {
                    dictionary::title_reading(&conversion::traditional(&entry.title))
                });
                if sounds.contains(&self.query) {
                    self.matches.push(index);
                }
            } else if entry.code == self.query {
                self.matches.insert(0, index);
            } else if entry.code.contains(&self.query)
                || entry.title.to_ascii_lowercase().contains(&self.query)
                || conversion::output(&entry.text, simplified)
                    .to_ascii_lowercase()
                    .contains(&self.query)
            {
                self.matches.push(index);
            }
        }
    }

    pub fn move_cursor(&mut self, direction: Move) {
        candidates::move_cursor(&mut self.cursor, self.matches.len(), direction);
    }

    pub fn choose(&self, number: Option<usize>, simplified: bool) -> Option<String> {
        let index = number.map_or(self.cursor, |index| {
            candidates::page_start(self.cursor) + index
        });
        self.matches
            .get(index)
            .map(|&index| conversion::output(&self.entries[index].text, simplified).into_owned())
    }

    pub fn view(&self, simplified: bool) -> String {
        let mut out = if self.query.is_empty() {
            if self.zhuyin {
                "注音搜尋"
            } else {
                "話術代碼 · Tab 注音"
            }
            .to_owned()
        } else {
            self.query.clone()
        };
        let pages = self.matches.len().div_ceil(PAGE_SIZE);
        if pages == 0 {
            out.push_str("  找不到話術");
        } else if pages > 1 {
            out.push_str(&format!("  {}/{}", self.cursor / PAGE_SIZE + 1, pages));
        }
        candidates::append_page(&mut out, &self.matches, self.cursor, |&index| {
            let entry = &self.entries[index];
            let title = conversion::output(&entry.title, simplified);
            let preview = conversion::output(&entry.text, simplified).replace('\n', " ↵ ");
            let mut chars = preview.chars();
            let preview: String = chars.by_ref().take(26).collect();
            let ellipsis = if chars.next().is_some() { "…" } else { "" };
            format!("{} · {title}  {preview}{ellipsis}", entry.code)
        });
        out
    }
}

pub fn is_code_key(key: u8) -> bool {
    key.is_ascii_lowercase() || matches!(key, b'_' | b'-')
}
