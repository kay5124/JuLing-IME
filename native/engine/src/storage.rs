use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

const PHRASE_LIMIT: u64 = 1024 * 1024;
const STARTER: &str = concat!(
    "\u{feff}# 每行一筆，使用 UTF-8 存檔。格式為 英文代碼|標題|繁體原文\r\n",
    "# 代碼可用英文字母、底線和連字號。內容可用 \\n 換行。\r\n",
    "hi|問候|您好，請問有什麼可以幫您的？\r\n",
    "wait|稍候|請稍候，我幫您確認。\r\n",
    "thanks|致謝|謝謝您的耐心等候。\r\n",
);

pub fn read_auto_select(dir: &Path) -> io::Result<bool> {
    match fs::read_to_string(dir.join("autoselect.txt")) {
        Ok(value) => match value.trim() {
            "on" => Ok(true),
            "off" => Ok(false),
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "自動選字設定無效",
            )),
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(true),
        Err(error) => Err(error),
    }
}

pub fn save_auto_select(dir: &Path, value: bool) -> io::Result<()> {
    write_new(
        dir,
        "autoselect.txt",
        if value { "on" } else { "off" },
        true,
    )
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
    let mut content = Vec::new();
    File::open(phrase_path(dir)?)?
        .take(PHRASE_LIMIT + 1)
        .read_to_end(&mut content)?;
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
            match publish_new(&temp, &dest) {
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
                result => result,
            }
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

#[cfg(windows)]
pub fn edit(dir: &Path) -> io::Result<()> {
    let system = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "找不到 Windows 系統資料夾"))?;
    std::process::Command::new(system.join("System32").join("notepad.exe"))
        .arg(phrase_path(dir)?)
        .spawn()?;
    Ok(())
}

#[cfg(not(windows))]
pub fn edit(_: &Path) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "記事本需要 Windows",
    ))
}
