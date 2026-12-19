use super::{is_code_key, Entry, HashSet};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default)]
pub(crate) struct Mark {
    pub category: String,
    pub starred: bool,
}

pub(crate) type Groups = BTreeMap<String, Mark>;

fn valid(category: &str) -> bool {
    category.chars().count() <= 16
        && !category.chars().any(char::is_control)
        && !matches!(category, "全部" | "星號" | "常用" | "未分類" | "待修正")
}

pub(crate) fn parse(raw: &str, entries: &[Entry]) -> Result<Groups, String> {
    let error = "分類檔損壞，請先還原 phrase-groups.txt。原有話術仍能使用。";
    let mut groups = Groups::new();
    let mut codes = HashSet::new();
    for line in raw.lines() {
        let mut fields = line.split('\t');
        let code = fields.next().unwrap_or_default();
        let starred = match fields.next() {
            Some("1") => true,
            Some("0") => false,
            _ => return Err(error.into()),
        };
        let category = fields.next().ok_or(error)?;
        if fields.next().is_some()
            || code.is_empty()
            || !code.bytes().all(is_code_key)
            || !codes.insert(code)
            || !valid(category)
        {
            return Err(error.into());
        }
        set(&mut groups, code, Some(category), Some(starred))?;
    }
    retain(&mut groups, entries);
    Ok(groups)
}

pub(super) fn retain(groups: &mut Groups, entries: &[Entry]) {
    let codes: HashSet<_> = entries.iter().map(|e| e.code.as_str()).collect();
    groups.retain(|code, _| codes.contains(code.as_str()));
}

pub(super) fn set(
    groups: &mut Groups,
    code: &str,
    category: Option<&str>,
    starred: Option<bool>,
) -> Result<(), String> {
    if code.is_empty() {
        return Err("請先修正勾選的話術，再設定分類或星號。".into());
    }
    let mark = groups.entry(code.into()).or_default();
    if let Some(category) = category.map(str::trim) {
        if !valid(category) {
            return Err("請換個分類名稱，最多 16 個字，不能使用系統分類名稱或控制字元。".into());
        }
        mark.category = category.to_owned();
    }
    if let Some(starred) = starred {
        mark.starred = starred;
    }
    if !mark.starred && mark.category.is_empty() {
        groups.remove(code);
    }
    Ok(())
}

pub(crate) fn categories(groups: &Groups) -> Vec<String> {
    groups
        .values()
        .map(|m| &m.category)
        .filter(|name| !name.is_empty())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .cloned()
        .collect()
}

pub(super) fn encode(groups: &Groups) -> String {
    let mut output = String::new();
    for (code, mark) in groups {
        output.push_str(code);
        output.push_str(if mark.starred { "\t1\t" } else { "\t0\t" });
        output.push_str(&mark.category);
        output.push('\n');
    }
    output
}
