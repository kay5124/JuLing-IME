use crate::storage;
use std::{
    fs::{self, OpenOptions},
    io::{self, ErrorKind},
    path::Path,
};

const FILE: &str = "selection-memory.txt";
const MAX: usize = 256;

#[derive(Default)]
pub(crate) struct Memory {
    pub enabled: bool,
    pub generation: u64,
    entries: Vec<(String, String)>,
}

fn invalid() -> io::Error {
    io::Error::new(ErrorKind::InvalidData, "選字記憶格式錯誤")
}

impl Memory {
    pub fn read(dir: &Path) -> io::Result<Self> {
        let data = match storage::read_file(&dir.join(FILE)) {
            Ok(data) => data,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                return Ok(Self {
                    enabled: true,
                    ..Self::default()
                })
            }
            Err(e) => return Err(e),
        };
        let mut lines = data.lines();
        let (switch, generation) = lines
            .next()
            .and_then(|s| s.split_once('\t'))
            .ok_or_else(invalid)?;
        let mut state = Self {
            enabled: match switch {
                "on" => true,
                "off" => false,
                _ => return Err(invalid()),
            },
            generation: generation.parse().map_err(|_| invalid())?,
            entries: Vec::new(),
        };
        for row in lines {
            let (key, word) = row.split_once('\t').ok_or_else(invalid)?;
            if state.entries.len() == MAX
                || key.is_empty()
                || key.len() > 64
                || !key.bytes().all(|c| c.is_ascii_graphic())
                || word.chars().count() * 2 != key.len()
                || word.chars().any(|c| c.is_ascii() || c.is_whitespace())
            {
                return Err(invalid());
            }
            state.entries.push((key.into(), word.into()));
        }
        Ok(state)
    }

    fn update(
        dir: &Path,
        clearing: bool,
        change: impl FnOnce(&mut Self) -> bool,
    ) -> io::Result<()> {
        fs::create_dir_all(dir)?;
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(dir.join(".selection-memory.lock"))?;
        lock.try_lock().map_err(io::Error::from)?;
        let mut state = match Self::read(dir) {
            Err(e) if clearing && e.kind() == ErrorKind::InvalidData => Self {
                generation: 1,
                ..Self::default()
            },
            value => value?,
        };
        if !change(&mut state) {
            return Ok(());
        }
        let mut out = format!(
            "{}\t{}\n",
            if state.enabled { "on" } else { "off" },
            state.generation
        );
        for (key, word) in state.entries {
            out.push_str(&format!("{key}\t{word}\n"));
        }
        storage::write_atomic(dir, FILE, &out, true)
    }
}

pub fn read_memory(dir: &Path) -> io::Result<bool> {
    Ok(Memory::read(dir)?.enabled)
}

pub fn save_memory(dir: &Path, enabled: bool) -> io::Result<()> {
    Memory::update(dir, false, |state| {
        if state.enabled == enabled {
            return false;
        }
        state.enabled = enabled;
        state.generation = state.generation.wrapping_add(1);
        true
    })
}

pub fn clear_memory(dir: &Path) -> io::Result<()> {
    Memory::update(dir, true, |state| {
        state.entries.clear();
        state.generation = state.generation.wrapping_add(1);
        true
    })
}
