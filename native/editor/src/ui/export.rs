//! 匯出話術：先講清楚會分享哪些，確認後才選存檔位置。
//!
//! 只讀已儲存的話術，寫到一半的內容、勾選與篩選都原封不動。

use super::*;

const FILE_NAME: &str = "句翎話術.txt";

#[derive(Clone, Debug, PartialEq)]
pub struct Export {
    /// 確認時列出的有效話術；不會是空的，因為引擎把空清單當成全部。
    pub indices: Vec<usize>,
    /// 因為待修正而不匯出的筆數。
    pub pending: usize,
    /// 上次選的位置不能用的原因。
    pub problem: Option<String>,
}

impl App {
    pub(super) fn ask_export(&self) {
        let chosen: Vec<usize> = if self.batch() {
            self.ticks.borrow().iter().copied().collect()
        } else {
            (0..self.count()).collect()
        };
        let total = chosen.len();
        let indices: Vec<usize> = chosen
            .into_iter()
            .filter(|&index| self.entry(index).is_some_and(|e| !e.code.is_empty()))
            .collect();
        self.set_bar(if total == 0 {
            Bar::Notice("還沒有已儲存的話術可以匯出。".into())
        } else if indices.is_empty() {
            let scope = if self.batch() { "勾選的" } else { "" };
            Bar::Notice(format!("{scope}話術都是「待修正」，修好並儲存後才能匯出。"))
        } else {
            Bar::Export(Export {
                pending: total - indices.len(),
                indices,
                problem: None,
            })
        });
    }

    pub(super) fn export_question(&self, export: &Export) -> String {
        if let Some(problem) = &export.problem {
            return problem.clone();
        }
        let count = export.indices.len();
        let mut text = if self.batch() {
            format!("只匯出勾選的 {count} 則話術和分類，不含星號。")
        } else {
            let view: BTreeSet<_> = self.view.borrow().iter().copied().collect();
            let hidden = export.indices.iter().filter(|i| !view.contains(i)).count();
            let more = match hidden {
                0 => String::new(),
                _ => format!("（包含左邊沒顯示的 {hidden} 則）"),
            };
            format!("你沒有勾選，要匯出全部 {count} 則話術和分類嗎？{more}不含星號。")
        };
        if export.pending > 0 {
            text += &format!("\n{} 則「待修正」不會匯出。", export.pending);
        }
        if self.dirty() {
            text += "\n還沒儲存的內容不會匯出。";
        }
        text
    }

    /// 選檔期間會跑對話框自己的訊息迴圈，回來時視窗可能已經關了。
    pub(super) fn export(&self, export: Export) {
        let picked = (self.saver)(self.hwnd.get());
        if self.hwnd.get().is_invalid() {
            return;
        }
        let Some(path) = picked.map(as_txt) else {
            self.set_bar(Bar::Idle);
            self.set_focus(EXPORT);
            return;
        };
        let retry = |problem| {
            self.set_bar(Bar::Export(Export {
                problem: Some(problem),
                ..export.clone()
            }))
        };
        if path.exists() {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            retry(format!(
                "已經有「{}」了，原本的檔案沒有被改掉。請換一個檔名。",
                clip(&name, 30)
            ));
            return;
        }
        let result = match self.store.borrow().as_ref() {
            Some(store) => store.export(&path, &export.indices),
            None => return,
        };
        match result {
            Ok(count) => {
                self.set_bar(Bar::Done(format!("✓ 已匯出 {count} 則")));
                self.set_focus(EXPORT);
            }
            Err(error) => retry(format!("沒有匯出成功：{error}\n你的話術沒有變動。")),
        }
    }
}

/// 匯入只認 .txt，打了別的副檔名也補上。
fn as_txt(path: PathBuf) -> PathBuf {
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("txt"))
    {
        return path;
    }
    let mut name = path.into_os_string();
    name.push(".txt");
    name.into()
}

/// Windows 標準存檔視窗；按取消回傳 `None`。
/// 不用系統的「要取代嗎」，因為同名檔案一律不覆蓋。
pub fn pick_target(owner: HWND) -> Option<PathBuf> {
    let mut path = vec![0u16; 32_768];
    for (slot, unit) in path.iter_mut().zip(FILE_NAME.encode_utf16()) {
        *slot = unit;
    }
    let mut request = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: w!("話術檔 (*.txt)\0*.txt\0"),
        lpstrFile: PWSTR(path.as_mut_ptr()),
        nMaxFile: path.len() as u32,
        lpstrTitle: w!("選擇話術檔要存在哪裡"),
        lpstrDefExt: w!("txt"),
        Flags: OFN_EXPLORER | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    if !unsafe { GetSaveFileNameW(&mut request) }.as_bool() {
        return None;
    }
    let end = path.iter().position(|&unit| unit == 0)?;
    Some(OsString::from_wide(&path[..end]).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_is_always_a_txt() {
        for (picked, saved) in [
            ("話術.txt", "話術.txt"),
            ("話術.TXT", "話術.TXT"),
            ("話術.csv", "話術.csv.txt"),
            ("話術", "話術.txt"),
        ] {
            assert_eq!(as_txt(picked.into()), PathBuf::from(saved));
        }
    }
}
