pub(crate) mod groups;
use crate::{phrases::is_code_key, storage};
use std::{
    collections::HashSet,
    ops::Range,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    /// 從檔案讀回時，空代碼代表待修正，不能用於輸入。
    pub code: String,
    pub title: String,
    pub text: String,
}

struct Document {
    entries: Vec<Entry>,
    lines: Vec<Range<usize>>,
    first_problem: Option<usize>,
}

pub struct ImportPlan {
    pub added: usize,
    pub skipped: usize,
    original: String,
    original_groups: String,
    groups: groups::Groups,
    updated: String,
}

const CATEGORY: &str = "# JuLing-category\t";

fn shared_categories(input: &str) -> Result<groups::Groups, String> {
    let mut result = groups::Groups::new();
    for line in input.trim_start_matches('\u{feff}').lines() {
        if let Some(meta) = line.strip_prefix(CATEGORY) {
            let invalid = "匯入檔的分類資料有誤，請重新匯出。";
            let (code, name) = meta.split_once('\t').ok_or(invalid)?;
            let code = code.to_ascii_lowercase();
            if code.is_empty()
                || !code.bytes().all(is_code_key)
                || name.is_empty()
                || name.trim() != name
                || result.contains_key(&code)
            {
                return Err(invalid.into());
            }
            groups::set(&mut result, &code, Some(name), Some(false))?;
        }
    }
    Ok(result)
}

fn parse(raw: &str) -> Result<Document, String> {
    parse_lines(raw, false)
}

fn parse_lines(raw: &str, importing: bool) -> Result<Document, String> {
    let mut codes = HashSet::new();
    let mut first_problem = None;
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
        let body = parts.next();
        let text = body.unwrap_or_default().replace("\\n", "\n");
        if code.is_empty()
            || !code.bytes().all(is_code_key)
            || title.is_empty()
            || text.trim().is_empty()
            || line.contains(['\0', '\r'])
            || (!importing && !codes.insert(code.clone()))
        {
            if importing {
                return Err(format!(
                    "匯入檔第 {} 行無法辨識。請選擇句翎的話術檔，原有話術不會變動。",
                    index + 1
                ));
            }
            first_problem.get_or_insert(index + 1);
            let (title, text) = if body.is_some() {
                (title.replace(['\0', '\r'], "�"), text)
            } else {
                (String::new(), line.to_owned())
            };
            entries.push(Entry {
                code: String::new(),
                title,
                text: text.replace('\0', "�").replace('\r', "\n"),
            });
        } else {
            entries.push(Entry {
                code,
                title: title.to_owned(),
                text,
            });
        }
        lines.push(range);
    }
    Ok(Document {
        entries,
        lines,
        first_problem,
    })
}

pub(crate) fn entries_from(raw: &str) -> Result<Vec<Entry>, String> {
    let mut doc = parse(raw)?;
    doc.entries.retain(|entry| !entry.code.is_empty());
    if doc.entries.is_empty() {
        if let Some(line) = doc.first_problem {
            return Err(format!("第 {line} 行待修正，請開啟「句翎話術庫」。"));
        }
    }
    Ok(doc.entries)
}

pub fn user_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .map(|p| p.join("PIME").join("Wheat"))
}

pub struct Library {
    groups: groups::Groups,
    group_raw: String,
    dir: PathBuf,
    raw: String,
    document: Document,
    backup_needed: bool,
}

impl Library {
    pub fn open() -> Result<Self, String> {
        Self::open_at(user_dir().ok_or("找不到個人資料夾。請從開始功能表開啟句翎話術庫。")?)
    }

    pub fn open_at(dir: PathBuf) -> Result<Self, String> {
        let path = dir.join("phrases.txt");
        let raw = storage::read_phrases(&dir)
            .map_err(|e| format!("無法開啟話術庫。{e}\n{}", path.display()))?;
        let document = parse(&raw)?;
        let backup_needed = document.first_problem.is_some();
        let group_raw = storage::read_groups(&dir)?;
        let groups = groups::parse(&group_raw, &document.entries)?;
        Ok(Self {
            groups,
            group_raw,
            dir,
            raw,
            document,
            backup_needed,
        })
    }

    pub fn entries(&self) -> &[Entry] {
        &self.document.entries
    }

    pub fn category(&self, index: usize) -> &str {
        self.entries()
            .get(index)
            .and_then(|e| self.groups.get(&e.code))
            .map_or("", |m| m.category.as_str())
    }

    pub fn starred(&self, index: usize) -> bool {
        self.entries()
            .get(index)
            .and_then(|e| self.groups.get(&e.code))
            .is_some_and(|m| m.starred)
    }

    pub fn categories(&self) -> Vec<String> {
        groups::categories(&self.groups)
    }

    pub fn organize(
        &mut self,
        indices: &[usize],
        category: Option<&str>,
        starred: Option<bool>,
    ) -> Result<(), String> {
        if indices.is_empty() {
            return Err("請先勾選話術。".into());
        }
        let mut groups = self.groups.clone();
        for &i in indices {
            let entry = self.entries().get(i).ok_or("請重新選擇話術。")?;
            groups::set(&mut groups, &entry.code, category, starred)?;
        }
        let encoded = groups::encode(&groups);
        self.group_raw = storage::replace_phrases(
            &self.dir,
            (&self.raw, &self.raw),
            (&self.group_raw, &encoded, &encoded),
            self.backup_needed,
        )?;
        self.backup_needed = false;
        self.groups = groups;
        Ok(())
    }

    /// 空索引表示使用者已確認要分享全部。只輸出已儲存且有效的話術。
    pub fn export(&self, path: &Path, indices: &[usize]) -> Result<usize, String> {
        let selected: HashSet<_> = indices.iter().copied().collect();
        if selected.iter().any(|&i| i >= self.entries().len()) {
            return Err("請重新勾選要匯出的話術。".into());
        }
        let mut output = String::from("\u{feff}");
        let mut count = 0;
        for (i, entry) in self.entries().iter().enumerate() {
            if entry.code.is_empty() || (!selected.is_empty() && !selected.contains(&i)) {
                continue;
            }
            let category = self.category(i);
            if !category.is_empty() {
                append_line(
                    &mut output,
                    &format!("{CATEGORY}{}\t{category}", entry.code),
                );
            }
            let line = &self.raw[self.document.lines[i].clone()];
            append_line(&mut output, line.trim_end_matches(['\r', '\n']));
            count += 1;
        }
        if count == 0 {
            return Err("沒有可匯出的話術。請先儲存或修正話術。".into());
        }
        if output.len() as u64 > storage::PHRASE_LIMIT {
            return Err("分享檔超過 1 MB，請分批勾選匯出。".into());
        }
        storage::export_file(path, &output)?;
        Ok(count)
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
        let shared = shared_categories(&input)?;
        let mut groups = self.groups.clone();
        for (entry, range) in source.entries.iter().zip(source.lines) {
            if codes.contains(entry.code.as_str()) || texts.contains(entry.text.as_str()) {
                continue;
            }
            codes.insert(&entry.code);
            texts.insert(&entry.text);
            if let Some(mark) = shared.get(&entry.code) {
                groups.insert(entry.code.clone(), mark.clone());
            }
            append_line(&mut updated, input[range].trim_end_matches(['\r', '\n']));
            added += 1;
        }
        if updated.len() as u64 > storage::PHRASE_LIMIT {
            return Err("匯入後話術庫會超過 1 MB，請選擇較小的檔案。".into());
        }
        if groups::encode(&groups).len() as u64 > storage::PHRASE_LIMIT {
            return Err("匯入後分類檔會超過 1 MB，請減少分類。".into());
        }
        Ok(ImportPlan {
            added,
            skipped: source.entries.len() - added,
            original: self.raw.clone(),
            original_groups: self.group_raw.clone(),
            groups,
            updated,
        })
    }

    pub fn apply_import(&mut self, plan: ImportPlan) -> Result<(), String> {
        if plan.original != self.raw || plan.original_groups != self.group_raw {
            return Err("話術庫已變更，請重新選擇匯入檔案。".into());
        }
        if plan.updated == self.raw {
            return Ok(());
        }
        let document = parse(&plan.updated)?;
        self.persist(plan.updated, document, plan.groups, false)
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

    pub fn save(&mut self, index: Option<usize>, entry: Entry) -> Result<usize, String> {
        let category = index.map_or("", |i| self.category(i)).to_owned();
        let starred = index.is_some_and(|i| self.starred(i));
        self.save_organized(index, entry, &category, starred)
    }

    pub fn save_organized(
        &mut self,
        index: Option<usize>,
        mut entry: Entry,
        category: &str,
        starred: bool,
    ) -> Result<usize, String> {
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
            if self.entries()[i].code != entry.code {
                self.check_release(i)?;
            }
            let original = &self.raw[range.clone()];
            let original = original.strip_suffix('\n').unwrap_or(original);
            let end = range.start + original.strip_suffix('\r').unwrap_or(original).len();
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
        let mut groups = self.groups.clone();
        groups::set(&mut groups, &entry.code, Some(category), Some(starred))?;
        self.persist(updated, document, groups, false)?;
        Ok(saved)
    }

    pub fn delete(&mut self, index: usize) -> Result<(), String> {
        self.delete_many(&[index])
    }

    pub fn delete_many(&mut self, indices: &[usize]) -> Result<(), String> {
        let selected: HashSet<_> = indices.iter().copied().collect();
        if selected.is_empty() || selected.iter().any(|&i| i >= self.entries().len()) {
            return Err("請重新勾選要刪除的話術。".into());
        }
        let mut updated = String::with_capacity(self.raw.len());
        let mut start = 0;
        for (i, line) in self.document.lines.iter().enumerate() {
            if selected.contains(&i) {
                updated.push_str(&self.raw[start..line.start]);
                start = line.end;
            }
        }
        updated.push_str(&self.raw[start..]);
        let document = parse(&updated)?;
        let remaining = self
            .entries()
            .iter()
            .enumerate()
            .filter_map(|(i, e)| (!selected.contains(&i)).then_some(e));
        if !remaining.eq(&document.entries) {
            return Err("有重複代碼，請先修正或一併勾選重複的話術。".into());
        }
        self.persist(updated, document, self.groups.clone(), true)
    }

    // 原代碼消失後，下一筆同名話術不能在未經確認下自動啟用。
    fn check_release(&self, index: usize) -> Result<(), String> {
        let code = &self.entries()[index].code;
        if !code.is_empty() && self.document.first_problem.is_some() {
            for (entry, range) in self
                .entries()
                .iter()
                .zip(&self.document.lines)
                .skip(index + 1)
            {
                if entry.code.is_empty()
                    && self.raw[range.clone()]
                        .split_once('|')
                        .is_some_and(|(other, _)| other.trim().eq_ignore_ascii_case(code))
                {
                    return Err(format!("代碼「{code}」有重複，請先處理「待修正」的話術。"));
                }
            }
        }
        Ok(())
    }

    fn range(&self, index: usize) -> Result<Range<usize>, String> {
        self.document
            .lines
            .get(index)
            .cloned()
            .ok_or_else(|| "請重新選擇話術。".into())
    }

    fn persist(
        &mut self,
        updated: String,
        document: Document,
        mut groups: groups::Groups,
        deleting: bool,
    ) -> Result<(), String> {
        let staged = groups::encode(&groups);
        groups::retain(&mut groups, &document.entries);
        self.group_raw = storage::replace_phrases(
            &self.dir,
            (&self.raw, &updated),
            (&self.group_raw, &staged, &groups::encode(&groups)),
            deleting || self.backup_needed,
        )?;
        self.groups = groups;
        self.backup_needed = false;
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
