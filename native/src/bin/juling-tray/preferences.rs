//! 選單上的全域偏好。不使用 Engine 的查詞功能，建置時才能把詞庫排除在外。
use juling_engine as engine;
use std::{io, path::Path};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Preference {
    Simplified = 11,
    FullWidth,
    AutoSelect,
    MixedInput,
    Prediction,
    Horizontal,
    Memory,
}

pub const ALL: [Preference; 7] = [
    Preference::Simplified,
    Preference::FullWidth,
    Preference::AutoSelect,
    Preference::MixedInput,
    Preference::Prediction,
    Preference::Horizontal,
    Preference::Memory,
];

/// 選單開啟當下的值；讀不到時是 `None`，不能切換，以免蓋掉原檔。
pub type Shown = [(Preference, Option<bool>); ALL.len()];

type Read = fn(&Path) -> io::Result<bool>;
type Save = fn(&Path, bool) -> io::Result<()>;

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
            Self::Horizontal => "橫排候選",
            Self::Memory => "選字記憶",
        }
    }

    pub fn key(self) -> char {
        match self {
            Self::Simplified => 'C',
            Self::FullWidth => 'W',
            Self::AutoSelect => 'A',
            Self::MixedInput => 'M',
            Self::Prediction => 'P',
            Self::Horizontal => 'H',
            Self::Memory => 'E',
        }
    }

    fn access(self) -> (Read, Save) {
        match self {
            Self::Simplified => (engine::read_mode, engine::save_mode),
            Self::FullWidth => (engine::read_full_width, engine::save_full_width),
            Self::AutoSelect => (engine::read_auto_select, engine::save_auto_select),
            Self::MixedInput => (engine::read_mixed_input, engine::save_mixed_input),
            Self::Prediction => (engine::read_prediction, engine::save_prediction),
            Self::Horizontal => (engine::read_horizontal, engine::save_horizontal),
            Self::Memory => (engine::read_memory, engine::save_memory),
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

    #[test]
    fn each_preference_is_saved_alone_and_reaches_a_running_engine() {
        let folder = Folder::new("alone");
        let dir = folder.0.as_path();
        let mut running = engine::Engine::new(dir.to_owned());
        assert!(!running.horizontal());
        assert!(running.mixed_input() && running.prediction());
        for item in ALL {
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
        assert!(!running.mixed_input() && !running.prediction());
        assert!(running.horizontal() && !running.memory_enabled());
        let mut second = engine::Engine::new(dir.to_owned());
        assert!(second.horizontal());
        second.toggle_horizontal();
        running.refresh_mode();
        assert!(!running.horizontal());
        second.toggle_horizontal();
        for item in ALL {
            let (_, value) = read(Some(dir))[item as usize - 11];
            item.save(dir, !value.unwrap()).unwrap();
        }
        running.refresh_mode();
        assert!(!running.simplified() && !running.full_width() && running.auto_select());
        assert!(!running.horizontal() && running.memory_enabled());
        assert!(running.mixed_input() && running.prediction());
    }

    #[test]
    fn unreadable_values_are_not_guessed() {
        assert!(read(None).iter().all(|(_, value)| value.is_none()));
        let folder = Folder::new("broken");
        std::fs::write(folder.0.join("width.txt"), "?").unwrap();
        std::fs::write(folder.0.join("mixed-input.txt"), "?").unwrap();
        std::fs::write(folder.0.join("prediction.txt"), "?").unwrap();
        std::fs::write(folder.0.join("horizontal.txt"), "?").unwrap();
        std::fs::write(folder.0.join("selection-memory.txt"), "?").unwrap();
        let shown = read(Some(&folder.0));
        assert_eq!(shown[6], (Preference::Memory, None));
        assert!(Preference::Memory.save(&folder.0, false).is_err());
        assert_eq!(shown[3], (Preference::MixedInput, None));
        assert_eq!(shown[4], (Preference::Prediction, None));
        assert_eq!(shown[5], (Preference::Horizontal, None));
        assert!(Preference::Horizontal.save(&folder.0, true).is_err());
        assert!(Preference::MixedInput.save(&folder.0, false).is_err());
        assert!(Preference::Prediction.save(&folder.0, false).is_err());
        assert_eq!(read(Some(&folder.0)), shown);
        assert_eq!(shown[1], (Preference::FullWidth, None));
        assert_eq!(shown[0], (Preference::Simplified, Some(false)));
    }

    #[test]
    fn a_failed_engine_switch_is_an_error() {
        let folder = Folder::new("engine");
        // 用資料夾佔住檔名，讓儲存一定失敗。
        for name in ["mixed-input.txt", "prediction.txt"] {
            std::fs::create_dir(folder.0.join(name)).unwrap();
        }
        for item in [Preference::MixedInput, Preference::Prediction] {
            assert!(item.save(&folder.0, false).is_err());
        }
    }
}
