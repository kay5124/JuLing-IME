//! 選單上的全域偏好。直接讀寫設定檔，不建立 Engine，以免把詞庫包進來。
use juling_engine as engine;
use std::{io, path::Path};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Preference {
    Simplified = 11,
    FullWidth,
    AutoSelect,
    MixedInput,
    Prediction,
}

pub const ALL: [Preference; 5] = [
    Preference::Simplified,
    Preference::FullWidth,
    Preference::AutoSelect,
    Preference::MixedInput,
    Preference::Prediction,
];

/// 選單開啟當下的值；讀不到時是 `None`，不能切換，以免蓋掉原檔。
pub type Shown = [(Preference, Option<bool>); ALL.len()];

type Read = fn(&Path) -> io::Result<bool>;
type Save = fn(&Path, bool) -> io::Result<()>;

// 引擎合入混打和預測的讀寫函式後，換掉 access 裡的這兩個並刪除。
fn pending_read(_: &Path) -> io::Result<bool> {
    Err(io::ErrorKind::Unsupported.into())
}

fn pending_save(_: &Path, _: bool) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

impl Preference {
    pub fn from_id(id: i32) -> Option<Self> {
        ALL.into_iter().find(|item| *item as i32 == id)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Simplified => "簡體輸出",
            Self::FullWidth => "全形標點",
            Self::AutoSelect => "自動選字",
            Self::MixedInput => "中英混打",
            Self::Prediction => "即時預測",
        }
    }

    pub fn key(self) -> char {
        match self {
            Self::Simplified => 'C',
            Self::FullWidth => 'W',
            Self::AutoSelect => 'A',
            Self::MixedInput => 'M',
            Self::Prediction => 'P',
        }
    }

    fn access(self) -> (Read, Save) {
        match self {
            Self::Simplified => (engine::read_mode, engine::save_mode),
            Self::FullWidth => (engine::read_full_width, engine::save_full_width),
            Self::AutoSelect => (engine::read_auto_select, engine::save_auto_select),
            Self::MixedInput | Self::Prediction => (pending_read, pending_save),
        }
    }

    pub fn save(self, dir: &Path, value: bool) -> io::Result<()> {
        self.access().1(dir, value)
    }
}

pub fn read(dir: Option<&Path>) -> Shown {
    ALL.map(|item| (item, dir.and_then(|dir| item.access().0(dir).ok())))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::path::PathBuf;

    /// 測試專用資料夾，不碰使用者的設定。
    pub struct Folder(pub PathBuf);

    impl Folder {
        pub fn new(test: &str) -> Self {
            let name = format!("juling-tray-settings-{}-{test}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            std::fs::create_dir(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    pub const CONNECTED: [Preference; 3] = [
        Preference::Simplified,
        Preference::FullWidth,
        Preference::AutoSelect,
    ];

    #[test]
    fn each_preference_is_saved_alone_and_reaches_a_running_engine() {
        let folder = Folder::new("alone");
        let dir = folder.0.as_path();
        let mut running = engine::Engine::new(dir.to_owned());
        for item in CONNECTED {
            let before = read(Some(dir));
            let (_, value) = before[item as usize - 11];
            item.save(dir, !value.unwrap()).unwrap();
            let expected = before.map(|(other, old)| {
                let new = if other == item {
                    old.map(|value| !value)
                } else {
                    old
                };
                (other, new)
            });
            assert_eq!(read(Some(dir)), expected);
        }
        running.refresh_mode();
        assert!(running.simplified() && running.full_width() && !running.auto_select());
    }

    #[test]
    fn unreadable_values_are_not_guessed() {
        assert!(read(None).iter().all(|(_, value)| value.is_none()));
        let folder = Folder::new("broken");
        std::fs::write(folder.0.join("width.txt"), "?").unwrap();
        let shown = read(Some(&folder.0));
        assert_eq!(shown[1], (Preference::FullWidth, None));
        assert_eq!(shown[0], (Preference::Simplified, Some(false)));
    }

    #[test]
    fn unavailable_engine_switches_stay_disabled() {
        let folder = Folder::new("pending");
        for item in ALL.into_iter().filter(|item| !CONNECTED.contains(item)) {
            assert!(item.access().0(&folder.0).is_err());
            assert!(item.save(&folder.0, true).is_err());
        }
        assert_eq!(std::fs::read_dir(&folder.0).unwrap().count(), 0);
    }
}
