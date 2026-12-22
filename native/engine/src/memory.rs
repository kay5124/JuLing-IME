use crate::storage;
use std::{
    borrow::Cow,
    collections::HashMap,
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
    index: HashMap<Vec<u8>, Cow<'static, str>>,
}

pub(crate) struct Update {
    generation: u64,
    choices: Vec<(String, String)>,
}

#[derive(Default)]
pub(crate) struct Writer {
    sender: Option<std::sync::mpsc::SyncSender<Update>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Writer {
    pub fn send(&mut self, dir: &Path, update: Update) {
        if self.sender.is_none() {
            let dir = dir.to_owned();
            let (sender, receiver) = std::sync::mpsc::sync_channel::<Update>(16);
            let Ok(thread) = std::thread::Builder::new()
                .name("selection-memory".into())
                .spawn(move || {
                    for update in receiver {
                        for _ in 0..20 {
                            match update.save(&dir) {
                                Err(err) if err.kind() == ErrorKind::WouldBlock => {
                                    std::thread::sleep(std::time::Duration::from_millis(5))
                                }
                                _ => break,
                            }
                        }
                    }
                })
            else {
                return;
            };
            self.thread = Some(thread);
            self.sender = Some(sender);
        }
        if let Some(sender) = &self.sender {
            let _ = sender.try_send(update);
        }
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.sender.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn remove_interrupted_writes(dir: &Path) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some((pid, serial)) = name
            .to_str()
            .and_then(|n| n.strip_prefix(".selection-memory.txt."))
            .and_then(|n| n.strip_suffix(".tmp"))
            .and_then(|n| n.split_once('.'))
        else {
            continue;
        };
        if [pid, serial]
            .iter()
            .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
            && entry.file_type()?.is_file()
        {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

impl Update {
    pub fn merge(&mut self, later: Self) {
        self.choices.extend(later.choices);
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        Memory::update(dir, false, |state| {
            if !state.enabled || state.generation != self.generation {
                return false;
            }
            for (key, word) in &self.choices {
                state.remember(key, word);
            }
            true
        })
    }
}

fn invalid() -> io::Error {
    io::Error::new(ErrorKind::InvalidData, "選字記憶格式錯誤")
}

impl Memory {
    pub fn load(dir: &Path) -> Self {
        let mut state = Self::read(dir).unwrap_or_default();
        if state.enabled {
            for (key, word) in &state.entries {
                if let Some(text) = crate::dictionary::remembered(key.as_bytes(), word) {
                    state
                        .index
                        .insert(key.as_bytes().to_vec(), Cow::Borrowed(text));
                } else if crate::dictionary::valid_memory_entry(key.as_bytes(), word) {
                    state
                        .index
                        .insert(key.as_bytes().to_vec(), Cow::Owned(word.clone()));
                }
            }
        }
        state
    }

    pub fn get(&self, key: &[u8]) -> Option<&str> {
        self.index.get(key).map(Cow::as_ref)
    }

    pub fn get_cow(&self, key: &[u8]) -> Option<Cow<'static, str>> {
        self.index.get(key).cloned()
    }

    pub fn has_choices(&self) -> bool {
        !self.index.is_empty()
    }

    fn remember(&mut self, key: &str, word: &str) {
        self.entries.retain(|(k, _)| k != key);
        if self.entries.len() == MAX {
            let (old, _) = self.entries.remove(0);
            self.index.remove(old.as_bytes());
        }
        self.entries.push((key.into(), word.into()));
    }

    pub fn learn(
        &mut self,
        choices: impl Iterator<Item = (Vec<u8>, Cow<'static, str>)>,
    ) -> Option<Update> {
        if !self.enabled {
            return None;
        }
        let mut updates = Vec::new();
        for (key, word) in choices {
            if key.is_empty()
                || key.len() > 64
                || word.chars().count() * 2 != key.len()
                || word.chars().any(|c| c.is_ascii() || c.is_whitespace())
                || !key.iter().all(u8::is_ascii_graphic)
            {
                continue;
            }
            let stored = if let Some(text) = crate::dictionary::remembered(&key, &word) {
                Cow::Borrowed(text)
            } else if crate::dictionary::valid_memory_entry(&key, &word) {
                Cow::Owned(word.into_owned())
            } else {
                continue;
            };
            self.index.insert(key.clone(), stored.clone());
            let key = String::from_utf8(key).ok()?;
            self.remember(&key, &stored);
            updates.push((key, stored.into_owned()));
        }
        (!updates.is_empty()).then_some(Update {
            generation: self.generation,
            choices: updates,
        })
    }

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
            index: HashMap::new(),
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
        for attempt in 0..=5 {
            match lock.try_lock().map_err(io::Error::from) {
                Ok(()) => break,
                Err(e) if e.kind() == ErrorKind::WouldBlock && attempt < 5 => {
                    std::thread::sleep(std::time::Duration::from_millis(2))
                }
                Err(e) => return Err(e),
            }
        }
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
        storage::write_atomic(dir, FILE, &out, true)?;
        if clearing {
            remove_interrupted_writes(dir)?;
        }
        Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_unique_entries_and_old_batches_cannot_resurrect_erased_words() {
        let mut state = Memory::default();
        for n in 0..=MAX {
            state.remember(&format!("{n:04}"), "詞庫");
        }
        assert_eq!(state.entries.len(), MAX);
        assert_eq!(state.entries[0].0, "0001");
        state.remember("0001", "選字");
        assert_eq!(state.entries.len(), MAX);
        assert_eq!(state.entries.last().unwrap().1, "選字");
        let dir = std::env::temp_dir().join(format!("juling-memory-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let update = Update {
            generation: 0,
            choices: vec![("AA".into(), "甲".into())],
        };
        let second = Update {
            generation: 0,
            choices: vec![("BB".into(), "乙".into())],
        };
        update.save(&dir).unwrap();
        second.save(&dir).unwrap();
        assert_eq!(Memory::read(&dir).unwrap().entries.len(), 2);
        clear_memory(&dir).unwrap();
        update.save(&dir).unwrap();
        assert!(Memory::read(&dir).unwrap().entries.is_empty());
        for file in [FILE, ".selection-memory.lock"] {
            fs::remove_file(dir.join(file)).unwrap();
        }
        fs::remove_dir(dir).unwrap();
    }
}
