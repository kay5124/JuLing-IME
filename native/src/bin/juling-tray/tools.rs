//! 選單能開啟的工具。檔名和參數都固定，只找自己所在的資料夾。
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    process::{Child, Command},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool {
    Settings = 1,
    Library,
    Update,
    Repair,
}

pub const ALL: [Tool; 4] = [Tool::Settings, Tool::Library, Tool::Update, Tool::Repair];

impl Tool {
    pub fn from_id(id: i32) -> Option<Self> {
        ALL.into_iter().find(|tool| *tool as i32 == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Settings => "開啟設定(&S)",
            Self::Library => "話術庫(&L)",
            Self::Update => "檢查更新(&U)",
            Self::Repair => "一鍵重新啟用(&R)",
        }
    }

    fn command(self) -> (&'static str, &'static [&'static str]) {
        const EDITOR: &str = concat!("JuLingEditor-", env!("CARGO_PKG_VERSION"), ".exe");
        const UPDATE: &str = concat!("JuLingUpdate-", env!("CARGO_PKG_VERSION"), ".exe");
        match self {
            Self::Settings => (EDITOR, &["--settings"]),
            Self::Library => (EDITOR, &[]),
            Self::Update => (UPDATE, &["--interactive"]),
            Self::Repair => ("juling-enable.exe", &["--repair"]),
        }
    }

    /// 設定和話術庫再開一次會叫出原視窗；更新和重新啟用則不能同時跑兩份。
    fn single(self) -> bool {
        matches!(self, Self::Update | Self::Repair)
    }
}

/// 四個工具都在，才算完整安裝。
pub fn complete(dir: &Path) -> bool {
    ALL.iter().all(|tool| dir.join(tool.command().0).is_file())
}

#[derive(PartialEq, Debug)]
pub enum Outcome {
    Started(u32),
    /// 雙擊等連續操作，當成同一次。
    Repeated,
    StillRunning,
    Failed,
}

const REPEAT: Duration = Duration::from_millis(800);

pub struct Launcher {
    dir: PathBuf,
    spawn: fn(&mut Command) -> std::io::Result<Child>,
    last: RefCell<[Option<(Instant, Child)>; ALL.len()]>,
}

impl Launcher {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            spawn: Command::spawn,
            last: RefCell::default(),
        }
    }

    pub fn open(&self, tool: Tool) -> Outcome {
        let mut last = self.last.borrow_mut();
        let slot = &mut last[tool as usize - 1];
        if let Some((time, child)) = slot {
            if time.elapsed() < REPEAT {
                return Outcome::Repeated;
            }
            if tool.single() && matches!(child.try_wait(), Ok(None)) {
                return Outcome::StillRunning;
            }
        }
        let (name, args) = tool.command();
        let file = self.dir.join(name);
        if !file.is_absolute() || !file.is_file() {
            return Outcome::Failed;
        }
        match (self.spawn)(Command::new(file).args(args).current_dir(&self.dir)) {
            Ok(child) => {
                let id = child.id();
                *slot = Some((Instant::now(), child));
                Outcome::Started(id)
            }
            Err(_) => Outcome::Failed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(test: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("juling-tray-{}-{test}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn fill(&self) {
            for tool in ALL {
                std::fs::write(self.0.join(tool.command().0), "").unwrap();
            }
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// 用會等輸入的系統程式代替真正的工具，不會出現視窗。
    fn waiting(_: &mut Command) -> std::io::Result<Child> {
        use std::{os::windows::process::CommandExt, process::Stdio};
        Command::new("cmd.exe")
            .args(["/d", "/c", "set /p x="])
            .creation_flags(0x0800_0000)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
    }

    fn age(launcher: &Launcher, tool: Tool) {
        let mut last = launcher.last.borrow_mut();
        let (time, _) = last[tool as usize - 1].as_mut().unwrap();
        *time = Instant::now() - REPEAT;
    }

    #[test]
    fn commands_are_fixed() {
        let version = env!("CARGO_PKG_VERSION");
        let editor = format!("JuLingEditor-{version}.exe");
        let update = format!("JuLingUpdate-{version}.exe");
        let expected: [(&str, &[&str]); 4] = [
            (&editor, &["--settings"]),
            (&editor, &[]),
            (&update, &["--interactive"]),
            ("juling-enable.exe", &["--repair"]),
        ];
        assert_eq!(ALL.map(Tool::command), expected);
        assert_eq!(Tool::from_id(0), None);
        assert_eq!(Tool::from_id(5), None);
        assert!(ALL.iter().all(|t| Tool::from_id(*t as i32) == Some(*t)));
    }

    #[test]
    fn an_incomplete_folder_fails_without_starting_anything() {
        let folder = Folder::new("missing");
        let mut launcher = Launcher::new(folder.0.clone());
        launcher.spawn = |_| panic!("must not start");
        assert!(!complete(&folder.0));
        for tool in ALL {
            assert_eq!(launcher.open(tool), Outcome::Failed);
        }
        folder.fill();
        assert!(complete(&folder.0));
    }

    #[test]
    fn a_failed_start_can_be_retried_at_once() {
        let folder = Folder::new("retry");
        folder.fill();
        let mut launcher = Launcher::new(folder.0.clone());
        launcher.spawn = |_| Err(std::io::ErrorKind::PermissionDenied.into());
        assert_eq!(launcher.open(Tool::Update), Outcome::Failed);
        launcher.spawn = waiting;
        assert!(matches!(launcher.open(Tool::Update), Outcome::Started(_)));
    }

    #[test]
    fn repeats_are_ignored_and_single_tools_do_not_overlap() {
        let folder = Folder::new("repeat");
        folder.fill();
        let mut launcher = Launcher::new(folder.0.clone());
        launcher.spawn = waiting;
        for tool in ALL {
            assert!(matches!(launcher.open(tool), Outcome::Started(_)));
            assert_eq!(launcher.open(tool), Outcome::Repeated);
        }
        for tool in ALL {
            age(&launcher, tool);
            let result = launcher.open(tool);
            if tool.single() {
                assert_eq!(result, Outcome::StillRunning);
                // 關掉輸入讓它結束，之後就能再開。
                let mut last = launcher.last.borrow_mut();
                let (_, child) = last[tool as usize - 1].as_mut().unwrap();
                child.wait().unwrap();
                drop(last);
                assert!(matches!(launcher.open(tool), Outcome::Started(_)));
            } else {
                assert!(matches!(result, Outcome::Started(_)));
            }
        }
    }
}
