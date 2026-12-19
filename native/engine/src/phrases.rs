use std::{cell::OnceCell, io, path::Path};

use crate::{
    candidates::{self, Move, PAGE_SIZE},
    conversion, dictionary,
    library::groups,
    storage,
};

enum Filter {
    All,
    Stars,
    Category(String),
}

pub struct Picker {
    marks: groups::Groups,
    filters: Vec<Filter>,
    filter: usize,
    entries: Vec<crate::library::Entry>,
    sounds: Vec<OnceCell<String>>,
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
                "無法讀取句翎話術庫".into()
            }
        })?;
        let mut entries = crate::library::entries_from(&text)?;
        if entries.is_empty() {
            return Err("還沒有話術，請從「句翎話術庫」新增。".to_owned());
        }
        let marks = storage::read_groups(dir)
            .and_then(|raw| groups::parse(&raw, &entries))
            .unwrap_or_default();
        let mut filters = vec![Filter::All];
        let starred =
            |entry: &crate::library::Entry| marks.get(&entry.code).is_some_and(|m| m.starred);
        if entries.iter().any(starred) {
            filters.push(Filter::Stars);
            entries.sort_by_key(|e| !starred(e));
        }
        let categories = groups::categories(&marks);
        if !categories.is_empty() {
            filters.extend(categories.into_iter().map(Filter::Category));
            if entries
                .iter()
                .any(|e| marks.get(&e.code).is_none_or(|m| m.category.is_empty()))
            {
                filters.push(Filter::Category(String::new()));
            }
        }
        let mut picker = Self {
            marks,
            filters,
            filter: 0,
            sounds: vec![OnceCell::new(); entries.len()],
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

    pub fn has_filters(&self) -> bool {
        self.filters.len() > 1
    }

    pub fn switch_filter(&mut self, forward: bool, simplified: bool) {
        let len = self.filters.len();
        self.filter = (self.filter + if forward { 1 } else { len - 1 }) % len;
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
            let mark = self.marks.get(&entry.code);
            let included = match &self.filters[self.filter] {
                Filter::All => true,
                Filter::Stars => mark.is_some_and(|m| m.starred),
                Filter::Category(name) => mark.map_or("", |m| m.category.as_str()) == name,
            };
            if !included {
                continue;
            }
            if self.query.is_empty() {
                self.matches.push(index);
            } else if self.zhuyin {
                let sounds = self.sounds[index].get_or_init(|| {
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
                "輸入標題注音　Enter 填入"
            } else {
                "常用回覆　↑↓ 選擇　Enter 填入　Tab 注音"
            }
            .to_owned()
        } else {
            self.query.clone()
        };
        if self.has_filters() {
            let name = match &self.filters[self.filter] {
                Filter::All => "全部",
                Filter::Stars => "★ 星號",
                Filter::Category(name) if name.is_empty() => "未分類",
                Filter::Category(name) => name,
            };
            let hint = if !self.query.is_empty() {
                self.query.as_str()
            } else if self.zhuyin {
                "輸入標題注音"
            } else {
                "↑↓ 選擇　Enter 填入　Tab 注音"
            };
            out = format!("← {name} →　{hint}");
        }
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
            let star = if self.marks.get(&entry.code).is_some_and(|m| m.starred) {
                "★ "
            } else {
                ""
            };
            format!("{star}{} · {title}  {preview}{ellipsis}", entry.code)
        });
        out
    }
}

pub fn is_code_key(key: u8) -> bool {
    key.is_ascii_lowercase() || matches!(key, b'_' | b'-')
}
