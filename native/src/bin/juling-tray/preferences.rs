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

/// 引擎沒有公開這兩項的讀寫函式，只能經由 `Engine`；設定檔損壞時沿用引擎的預設值「開」。
fn switch(
    dir: &Path,
    value: bool,
    get: fn(&engine::Engine) -> bool,
    toggle: fn(&mut engine::Engine),
) -> io::Result<()> {
    let mut engine = engine::Engine::new(dir.to_owned());
    if get(&engine) != value {
        toggle(&mut engine);
    }
    // 儲存失敗時引擎會保留原值。
    if get(&engine) == value {
        Ok(())
    } else {
        Err(io::Error::other("無法儲存設定"))
    }
}

fn read_mixed_input(dir: &Path) -> io::Result<bool> {
    Ok(engine::Engine::new(dir.to_owned()).mixed_input())
}

fn save_mixed_input(dir: &Path, value: bool) -> io::Result<()> {
    use engine::Engine;
    switch(dir, value, Engine::mixed_input, Engine::toggle_mixed_input)
}

fn read_prediction(dir: &Path) -> io::Result<bool> {
    Ok(engine::Engine::new(dir.to_owned()).prediction())
}

fn save_prediction(dir: &Path, value: bool) -> io::Result<()> {
    use engine::Engine;
    switch(dir, value, Engine::prediction, Engine::toggle_prediction)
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
            Self::MixedInput => (read_mixed_input, save_mixed_input),
            Self::Prediction => (read_prediction, save_prediction),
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
        for item in ALL {
            let (_, value) = read(Some(dir))[item as usize - 11];
            item.save(dir, !value.unwrap()).unwrap();
        }
        running.refresh_mode();
        assert!(!running.simplified() && !running.full_width() && running.auto_select());
        assert!(running.mixed_input() && running.prediction());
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
