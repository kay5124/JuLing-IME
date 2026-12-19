use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

pub(crate) const PHRASE_LIMIT: u64 = 1024 * 1024;
const STARTER: &str = concat!(
    "\u{feff}# 每行一筆，使用 UTF-8 存檔。格式為 英文代碼|標題|繁體原文\r\n",
    "# 代碼可用英文字母、底線和連字號。內容可用 \\n 換行。\r\n",
);

pub fn read_full_width(dir: &Path) -> io::Result<bool> {
    match fs::read_to_string(dir.join("width.txt")) {
        Ok(value) => match value.trim() {
            "full" => Ok(true),
            "half" => Ok(false),
            _ => Err(io::Error::new(io::ErrorKind::InvalidData, "標點設定無效")),
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

pub fn save_full_width(dir: &Path, full: bool) -> io::Result<()> {
    write_new(dir, "width.txt", if full { "full" } else { "half" }, true)
}

pub fn read_auto_select(dir: &Path) -> io::Result<bool> {
    read_switch(dir, "autoselect.txt")
}

pub(crate) fn read_switch(dir: &Path, name: &str) -> io::Result<bool> {
    read_switch_or(dir, name, true)
}

const HORIZONTAL_FILE: &str = "horizontal.txt";

pub fn read_horizontal(dir: &Path) -> io::Result<bool> {
    read_switch_or(dir, HORIZONTAL_FILE, false)
}

pub fn save_horizontal(dir: &Path, value: bool) -> io::Result<()> {
    read_horizontal(dir)?;
    save_switch(dir, HORIZONTAL_FILE, value)
}

fn read_switch_or(dir: &Path, name: &str, default: bool) -> io::Result<bool> {
    match fs::read_to_string(dir.join(name)) {
        Ok(value) => match value.trim() {
            "on" => Ok(true),
            "off" => Ok(false),
            _ => Err(io::Error::new(io::ErrorKind::InvalidData, "開關設定無效")),
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(default),
        Err(error) => Err(error),
    }
}

pub fn save_auto_select(dir: &Path, value: bool) -> io::Result<()> {
    save_switch(dir, "autoselect.txt", value)
}

pub(crate) fn save_switch(dir: &Path, name: &str, value: bool) -> io::Result<()> {
    write_new(dir, name, if value { "on" } else { "off" }, true)
}

pub fn read_mode(dir: &Path) -> io::Result<bool> {
    match fs::read_to_string(dir.join("mode.txt")) {
        Ok(value) => Ok(value.trim_start_matches('\u{feff}').trim() == "simplified"),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

pub fn save_mode(dir: &Path, simplified: bool) -> io::Result<()> {
    let mode = if simplified {
        "simplified"
    } else {
        "traditional"
    };
    write_new(dir, "mode.txt", mode, true)
}

pub fn read_phrases(dir: &Path) -> io::Result<String> {
    read_file(&phrase_path(dir)?)
}

pub(crate) fn read_file(path: &Path) -> io::Result<String> {
    let mut content = Vec::new();
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "請選擇一般文字檔。",
        ));
    }
    file.take(PHRASE_LIMIT + 1).read_to_end(&mut content)?;
    if content.len() as u64 > PHRASE_LIMIT {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "話術檔超過 1 MB",
        ));
    }
    String::from_utf8(content)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "話術檔須使用 UTF-8"))
}

fn phrase_path(dir: &Path) -> io::Result<PathBuf> {
    let path = dir.join("phrases.txt");
    match path.try_exists() {
        Ok(true) => {}
        Ok(false) => write_new(dir, "phrases.txt", STARTER, false)?,
        Err(error) => return Err(error),
    }
    Ok(path)
}

fn write_new(dir: &Path, name: &str, text: &str, replace: bool) -> io::Result<()> {
    match write_atomic(dir, name, text, replace) {
        Err(error) if !replace && error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        result => result,
    }
}

pub(crate) fn export_file(path: &Path, text: &str) -> Result<(), String> {
    let invalid = "請另選一個新的 .txt 檔案。";
    let dir = path.parent().filter(|p| p.is_dir()).ok_or(invalid)?;
    let name = path.file_name().and_then(|s| s.to_str()).ok_or(invalid)?;
    if !path.is_absolute() || name.contains(':') || !name.to_ascii_lowercase().ends_with(".txt") {
        return Err(invalid.into());
    }
    write_atomic(dir, name, text, false).map_err(|e| match e.kind() {
        io::ErrorKind::AlreadyExists => "已經有同名檔案，請換一個檔名再匯出。".into(),
        _ => "匯出失敗，請確認儲存位置和磁碟空間。".into(),
    })
}

pub(crate) fn write_atomic(dir: &Path, name: &str, text: &str, replace: bool) -> io::Result<()> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    fs::create_dir_all(dir)?;
    let (mut file, temp) = loop {
        let serial = NEXT.fetch_add(1, Ordering::Relaxed);
        let temp = dir.join(format!(".{name}.{}.{}.tmp", std::process::id(), serial));
        match OpenOptions::new().write(true).create_new(true).open(&temp) {
            Ok(file) => break (file, temp),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    };
    let written = file
        .write_all(text.as_bytes())
        .and_then(|()| file.sync_all());
    drop(file);
    let dest = dir.join(name);
    let result = written.and_then(|()| {
        if replace {
            fs::rename(&temp, &dest)
        } else {
            publish_new(&temp, &dest)
        }
    });
    if !replace || result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

#[cfg(windows)]
fn publish_new(temp: &Path, dest: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileExW(existing: *const u16, new: *const u16, flags: u32) -> i32;
    }

    let temp = fs::canonicalize(temp)?;
    let dest = temp.with_file_name(dest.file_name().unwrap());
    let wide = |path: &Path| {
        path.as_os_str()
            .encode_wide()
            .chain([0])
            .collect::<Vec<_>>()
    };
    let (temp, dest) = (wide(&temp), wide(&dest));
    if unsafe { MoveFileExW(temp.as_ptr(), dest.as_ptr(), 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(windows))]
fn publish_new(temp: &Path, dest: &Path) -> io::Result<()> {
    fs::hard_link(temp, dest)
}

const GROUP_FILE: &str = "phrase-groups.txt";

pub(crate) fn read_groups(dir: &Path) -> Result<String, String> {
    match read_file(&dir.join(GROUP_FILE)) {
        Ok(raw) => Ok(raw),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(_) => Err("無法讀取分類檔 phrase-groups.txt，原有話術仍能使用。".into()),
    }
}

fn backup_phrases(dir: &Path, original: &str, groups: &str) -> io::Result<()> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let name = format!("phrases-recovery-{stamp}.txt");
    write_new(dir, &name, original, false)?;
    if read_file(&dir.join(name))? != original {
        return Err(io::Error::other("備份內容與原檔不符"));
    }
    if !groups.is_empty() {
        let name = format!("phrase-groups-recovery-{stamp}.txt");
        write_new(dir, &name, groups, false)?;
        if read_file(&dir.join(name))? != groups {
            return Err(io::Error::other("分類備份內容與原檔不符"));
        }
    }
    Ok(())
}

pub fn replace_phrases(
    dir: &Path,
    (previous, next): (&str, &str),
    (before, staged, after): (&str, &str, &str),
    backup: bool,
) -> Result<String, String> {
    if staged.len().max(after.len()) as u64 > PHRASE_LIMIT {
        return Err("分類檔超過 1 MB，請縮短分類名稱。".into());
    }
    if next.len() as u64 > PHRASE_LIMIT {
        return Err("話術庫超過 1 MB，請縮短內容後再儲存。".into());
    }
    let guard = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join(".phrases.lock"))
        .map_err(|_| "無法儲存，請確認個人資料夾可寫入。")?;
    guard
        .try_lock()
        .map_err(|_| "其他視窗正在儲存，請稍後再試。")?;
    let current =
        read_file(&dir.join("phrases.txt")).map_err(|_| "無法確認原檔，請重新開啟話術庫。")?;
    if current != previous || read_groups(dir)? != before {
        return Err("其他視窗已修改話術。請先保留編輯中的內容，再重新開啟話術庫。".into());
    }
    if backup {
        backup_phrases(dir, previous, before)
            .map_err(|_| "無法備份，原檔未變更。請確認磁碟空間與資料夾權限。")?;
    }
    if staged != before {
        write_new(dir, GROUP_FILE, staged, true).map_err(|_| "分類儲存失敗，原話術未變更。")?;
    }
    if previous != next && write_new(dir, "phrases.txt", next, true).is_err() {
        if staged != before && write_new(dir, GROUP_FILE, before, true).is_err() {
            return Err("話術未變更，分類無法還原，請重新開啟確認。".into());
        }
        return Err("儲存失敗，原檔未變更。請確認磁碟空間與資料夾權限。".into());
    }
    if staged != after && write_new(dir, GROUP_FILE, after, true).is_err() {
        return Ok(staged.into());
    }
    Ok(after.into())
}
