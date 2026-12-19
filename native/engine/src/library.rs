use crate::{phrases::is_code_key, storage};
use std::{
    collections::HashSet,
    ops::Range,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub code: String,
    pub title: String,
    pub text: String,
}

struct Document {
    entries: Vec<Entry>,
    lines: Vec<Range<usize>>,
}

pub struct ImportPlan {
    pub added: usize,
    pub skipped: usize,
    original: String,
    updated: String,
}

fn parse(raw: &str) -> Result<Document, String> {
    parse_lines(raw, false)
}

fn parse_lines(raw: &str, allow_repeated_codes: bool) -> Result<Document, String> {
    let mut codes = HashSet::new();
    let mut entries = Vec::new();
    let mut lines = Vec::new();
    let body = raw.trim_start_matches('\u{feff}');
    let mut offset = raw.len() - body.len();
    for (index, line) in body.split_inclusive('\n').enumerate() {
        let range = offset..offset + line.len();
        offset = range.end;
        let line = line.strip_suffix('\n').unwrap_or(line);
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let mut parts = line.splitn(3, '|');
        let code = parts.next().unwrap_or_default().trim().to_ascii_lowercase();
        let title = parts.next().unwrap_or_default().trim();
        let text = parts.next().unwrap_or_default();
        if code.is_empty()
            || !code.bytes().all(is_code_key)
            || (!allow_repeated_codes && !codes.insert(code.clone()))
            || title.is_empty()
            || text.trim().is_empty()
            || line.contains(['\0', '\r'])
        {
            if allow_repeated_codes {
                return Err(format!(
                    "匯入檔第 {} 行無法辨識。請選擇句翎的話術檔，原有話術不會變動。",
                    index + 1
                ));
            }
            return Err(format!(
                "話術庫第 {} 行格式錯誤或代碼重複。請先修正原檔，現有資料已保留。",
                index + 1
            ));
        }
        lines.push(range);
        entries.push(Entry {
            code,
            title: title.to_owned(),
            text: text.replace("\\n", "\n"),
        });
    }
    Ok(Document { entries, lines })
}

pub(crate) fn entries_from(raw: &str) -> Result<Vec<Entry>, String> {
    Ok(parse(raw)?.entries)
}

pub fn user_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .map(|p| p.join("PIME").join("Wheat"))
}

pub struct Library {
    dir: PathBuf,
    raw: String,
    document: Document,
}

impl Library {
    pub fn open() -> Result<Self, String> {
        Self::open_at(user_dir().ok_or("找不到個人資料夾。請從開始功能表開啟句翎話術庫。")?)
    }

    pub fn open_at(dir: PathBuf) -> Result<Self, String> {
        let path = dir.join("phrases.txt");
        let raw = storage::read_phrases(&dir)
            .map_err(|e| format!("無法開啟話術庫。{e}\n{}", path.display()))?;
        let document = parse(&raw)
            .map_err(|e| format!("{e}\n請用記事本檢查以下檔案：\n{}", path.display()))?;
        Ok(Self { dir, raw, document })
    }

    pub fn entries(&self) -> &[Entry] {
        &self.document.entries
    }

    pub fn preview_import(&self, path: &Path) -> Result<ImportPlan, String> {
        let input = storage::read_file(path).map_err(|e| format!("無法匯入話術。{e}"))?;
        let source = parse_lines(&input, true)?;
        if source.entries.is_empty() {
            return Err("這個檔案裡沒有話術。請選擇其他檔案。".into());
        }
        let mut codes: HashSet<_> = self.entries().iter().map(|e| e.code.as_str()).collect();
        let mut texts: HashSet<_> = self.entries().iter().map(|e| e.text.as_str()).collect();
        let mut updated = self.raw.clone();
        let mut added = 0;
        for (entry, range) in source.entries.iter().zip(source.lines) {
            if codes.contains(entry.code.as_str()) || texts.contains(entry.text.as_str()) {
                continue;
            }
            codes.insert(&entry.code);
            texts.insert(&entry.text);
            append_line(&mut updated, input[range].trim_end_matches(['\r', '\n']));
            added += 1;
        }
        if updated.len() as u64 > storage::PHRASE_LIMIT {
            return Err("匯入後話術庫會超過 1 MB，請選擇較小的檔案。".into());
        }
        Ok(ImportPlan {
            added,
            skipped: source.entries.len() - added,
            original: self.raw.clone(),
            updated,
        })
    }

    pub fn apply_import(&mut self, plan: ImportPlan) -> Result<(), String> {
        if plan.original != self.raw {
            return Err("話術庫已變更，請重新選擇匯入檔案。".into());
        }
        if plan.updated == self.raw {
            return Ok(());
        }
        let document = parse(&plan.updated)?;
        self.persist(plan.updated, document)
    }

    pub fn suggest_code(&self) -> String {
        let taken: HashSet<_> = self.entries().iter().map(|e| e.code.as_str()).collect();
        for i in 0..=taken.len() {
            let mut code = String::from("q");
            let mut n = i;
            loop {
                code.insert(1, (b'a' + (n % 26) as u8) as char);
                if n < 26 {
                    break;
                }
                n = n / 26 - 1;
            }
            if !taken.contains(code.as_str()) {
                return code;
            }
        }
        unreachable!()
    }

    pub fn save(&mut self, index: Option<usize>, mut entry: Entry) -> Result<usize, String> {
        entry.title = entry.title.trim().to_owned();
        entry.text = entry.text.replace("\r\n", "\n").replace('\r', "\n");
        entry.code = entry.code.trim().to_ascii_lowercase();
        if entry.title.is_empty() {
            return Err("請填寫標題，例如「問候」。".into());
        }
        if entry.text.trim().is_empty() {
            return Err("請填寫回覆內容。".into());
        }
        if entry.text.contains('\0') {
            return Err("回覆內容有無法顯示的字元，請重新輸入。".into());
        }
        if entry.title.contains(['|', '\n', '\r', '\0']) {
            return Err("標題只能有一行，直線請改用全形「｜」。".into());
        }
        if entry.code.is_empty() {
            entry.code = self.suggest_code();
        }
        if !entry.code.bytes().all(is_code_key) {
            return Err("快捷代碼只可用英文字母、底線或連字號，也可以留空讓系統填寫。".into());
        }
        if self
            .entries()
            .iter()
            .enumerate()
            .any(|(i, e)| Some(i) != index && e.code == entry.code)
        {
            return Err("這個快捷代碼用過了。請換一個，或清空讓系統填寫。".into());
        }
        let mut updated = self.raw.clone();
        let line = format!(
            "{}|{}|{}",
            entry.code,
            entry.title,
            entry.text.replace('\n', "\\n")
        );
        let saved = if let Some(i) = index {
            let range = self.range(i)?;
            let end = range.start + self.raw[range.clone()].trim_end_matches(['\r', '\n']).len();
            updated.replace_range(range.start..end, &line);
            i
        } else {
            append_line(&mut updated, &line);
            self.entries().len()
        };
        let document = parse(&updated)?;
        if document.entries.get(saved) != Some(&entry) {
            return Err("請在回覆內容直接按 Enter 換行，避免輸入反斜線接小寫 n。".into());
        }
        self.persist(updated, document)?;
        Ok(saved)
    }

    pub fn delete(&mut self, index: usize) -> Result<(), String> {
        let mut updated = self.raw.clone();
        updated.replace_range(self.range(index)?, "");
        let document = parse(&updated)?;
        self.persist(updated, document)
    }

    fn range(&self, index: usize) -> Result<Range<usize>, String> {
        self.document
            .lines
            .get(index)
            .cloned()
            .ok_or_else(|| "請重新選擇話術。".into())
    }

    fn persist(&mut self, updated: String, document: Document) -> Result<(), String> {
        storage::replace_phrases(&self.dir, &self.raw, &updated)?;
        self.raw = updated;
        self.document = document;
        Ok(())
    }
}

fn append_line(raw: &mut String, line: &str) {
    if !raw.is_empty() && raw != "\u{feff}" && !raw.ends_with('\n') {
        if !raw.ends_with('\r') {
            raw.push('\r');
        }
        raw.push('\n');
    }
    raw.push_str(line);
    raw.push_str("\r\n");
}
