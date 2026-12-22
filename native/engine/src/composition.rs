use std::ops::Range;

use crate::{
    bopomofo::Syllable,
    candidates,
    dictionary::{self, Prediction, MAX_SPAN},
    Preedit,
};

const LITERAL: [u8; 2] = [0, 0];
const ASCII: &str = " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~";

#[derive(Clone)]
pub struct Word {
    span: Range<usize>,
    pub text: &'static str,
}

pub struct Candidates {
    pub words: Vec<Word>,
    pub cursor: usize,
    pub expanded: bool,
    pub clamped_from: Option<usize>,
}

#[derive(Default)]
pub struct Composition {
    pub memory: crate::memory::Memory,
    pub auto_select: bool,
    pub pending: Syllable,
    syllables: Vec<[u8; 2]>,
    fixed: Vec<Word>,
    selected: Vec<Word>,
    cursor: usize,
}

impl Composition {
    pub fn is_empty(&self) -> bool {
        self.syllables.is_empty() && self.pending.is_empty()
    }

    pub fn has_completed(&self) -> bool {
        !self.syllables.is_empty()
    }

    pub fn can_choose(&self) -> bool {
        self.has_completed() && self.pending.is_empty() && self.syllables[self.target()] != LITERAL
    }

    fn target(&self) -> usize {
        self.cursor.saturating_sub(1)
    }

    pub fn insert_ascii(&mut self, key: u8) {
        let offset = usize::from(key - b' ');
        self.insert_word(&[LITERAL], &ASCII[offset..offset + 1]);
    }

    pub fn insert_literal(&mut self, text: &'static str) {
        self.insert_word(&[LITERAL], text);
    }

    pub fn finish_before_ascii(&mut self) {
        if self.pending.is_empty() || self.finish_syllable(0) {
            return;
        }
        let reading = self.pending.reading();
        self.pending.clear();
        for symbol in reading.chars() {
            self.insert_word(&[LITERAL], crate::bopomofo::symbol_text(symbol));
        }
    }

    fn insert_word(&mut self, keys: &[[u8; 2]], text: &'static str) {
        self.shift_selected(keys.len());
        let start = self.cursor;
        let end = start + keys.len();
        if let Some(index) = self
            .fixed
            .iter()
            .position(|word| word.span.start < start && start < word.span.end)
        {
            let word = self.fixed.remove(index);
            self.fixed.splice(
                index..index,
                word.span.clone().filter_map(|index| word.character(index)),
            );
        }
        for word in &mut self.fixed {
            if word.span.start >= start {
                word.span.start += keys.len();
                word.span.end += keys.len();
            }
        }
        self.syllables.splice(start..start, keys.iter().copied());
        let position = self.fixed.partition_point(|word| word.span.start < start);
        self.fixed.insert(
            position,
            Word {
                span: start..end,
                text,
            },
        );
        self.cursor = end;
    }

    pub fn predictions(&self) -> Vec<Prediction> {
        if self.cursor != self.syllables.len() {
            return Vec::new();
        }
        let path = self.best_path();
        if self.pending.is_empty() {
            let begin = self.fixed.last().map_or(0, |word| word.span.end);
            let mut page = Vec::new();
            let mut outcomes = std::collections::HashSet::new();
            let first = path
                .partition_point(|w| w.span.start < begin || self.cursor - w.span.start > MAX_SPAN);
            let path = &path[first..];
            for (i, word) in path.iter().enumerate() {
                let start = word.span.start;
                let text: String = path[i..].iter().map(|word| word.text).collect();
                let keys = &self.syllables[start..];
                let mut items = dictionary::completed(&text, keys);
                if !items.is_empty() && self.memory.has_choices() {
                    items.sort_by_cached_key(|item| {
                        let mut full = keys.as_flattened().to_vec();
                        full.extend_from_slice(item.append.as_flattened());
                        self.memory.get(&full) != Some(item.text)
                    });
                }
                if let Some(preferred) = self.memory.get(keys.as_flattened()) {
                    items.retain(|p| p.text != preferred);
                    items.insert(
                        0,
                        Prediction {
                            text: preferred,
                            replace: keys.len(),
                            append: &[],
                        },
                    );
                    items.truncate(candidates::PAGE_SIZE);
                }
                if items.is_empty() {
                    continue;
                }
                if page.is_empty() && items.len() == candidates::PAGE_SIZE {
                    return items;
                }
                let prefix: String = path[..i].iter().map(|w| w.text).collect();
                let filling = !page.is_empty();
                for item in items {
                    if filling && keys.len() == 1 && item.append.is_empty() {
                        continue;
                    }
                    if outcomes.insert(format!("{prefix}{}", item.text)) {
                        page.push(item);
                        if page.len() == candidates::PAGE_SIZE {
                            return page;
                        }
                    }
                }
            }
            return page;
        }
        let mut prefix = String::new();
        for word in path.iter().rev() {
            if self.syllables[word.span.start] == LITERAL || prefix.chars().count() >= 5 {
                break;
            }
            prefix.insert_str(0, word.text);
        }
        dictionary::predict(&prefix, &self.pending.reading())
    }

    pub fn adopt_prediction(&mut self, item: Prediction) {
        let start = self.cursor - item.replace;
        self.fixed = self.best_path();
        self.fixed.retain(|word| word.span.end <= start);
        self.pending.clear();
        self.syllables.extend_from_slice(item.append);
        self.cursor = self.syllables.len();
        let word = Word {
            span: start..self.cursor,
            text: item.text,
        };
        self.record_choice(&word);
        self.fixed
            .extend(word.span.clone().filter_map(|i| word.character(i)));
    }

    fn shift_selected(&mut self, len: usize) {
        self.selected.retain_mut(|word| {
            if word.span.start >= self.cursor {
                word.span.start += len;
                word.span.end += len;
            }
            word.span.end <= self.cursor || word.span.start > self.cursor
        });
    }

    fn record_choice(&mut self, chosen: &Word) {
        self.selected.retain(|word| {
            word.span.end <= chosen.span.start || word.span.start >= chosen.span.end
        });
        if self.memory.enabled {
            self.selected.push(chosen.clone());
        }
    }

    pub fn reload_memory(&mut self, memory: crate::memory::Memory) {
        if !memory.enabled || self.memory.generation != memory.generation {
            self.selected.clear();
        }
        self.memory = memory;
    }

    pub fn learn(&mut self) -> Option<crate::memory::Update> {
        if !self.pending.is_empty() {
            self.selected
                .retain(|word| word.span.start >= self.cursor || word.span.end <= self.cursor);
        }
        self.memory.learn(
            self.selected
                .drain(..)
                .map(|word| (self.syllables[word.span].as_flattened().to_vec(), word.text)),
        )
    }

    pub fn insert_component(&mut self, group: usize, value: u16) {
        self.pending.insert(group, value);
    }

    pub fn finish_syllable(&mut self, tone: u16) -> bool {
        let key = self.pending.key(tone);
        if !dictionary::has_reading(&key) {
            return false;
        }
        self.pending.clear();
        self.shift_selected(1);
        self.fixed.retain_mut(|word| {
            if word.span.start >= self.cursor {
                word.span.start += 1;
                word.span.end += 1;
            }
            word.span.end <= self.cursor || word.span.start > self.cursor
        });
        self.syllables.insert(self.cursor, key);
        self.cursor += 1;
        true
    }

    pub fn backspace(&mut self) {
        if self.pending.pop() || self.cursor == 0 {
            return;
        }
        self.cursor -= 1;
        self.syllables.remove(self.cursor);
        for words in [&mut self.selected, &mut self.fixed] {
            words.retain_mut(|word| {
                if word.span.contains(&self.cursor) {
                    return false;
                }
                if word.span.start > self.cursor {
                    word.span.start -= 1;
                    word.span.end -= 1;
                }
                true
            });
        }
    }

    pub fn move_cursor(&mut self, forward: bool) {
        self.cursor = if forward {
            (self.cursor + 1).min(self.syllables.len())
        } else {
            self.cursor.saturating_sub(1)
        };
    }

    pub fn display(&self) -> String {
        self.display_path(&self.best_path(), &self.pending.reading())
    }

    pub fn preedit(&self, choice: Option<&Word>) -> Preedit {
        let path = self.best_path();
        let pending = self.pending.reading();
        let text = self.display_path(&path, &pending);
        let (start, end) = match choice {
            Some(word) => (
                utf16_offset(&path, word.span.start, false),
                utf16_offset(&path, word.span.end, true),
            ),
            None => {
                let caret = utf16_offset(&path, self.cursor, true) + pending.encode_utf16().count();
                (caret, caret)
            }
        };
        Preedit { text, start, end }
    }

    fn display_path(&self, path: &[Word], pending: &str) -> String {
        let mut output = String::new();
        let mut inserted = false;
        for word in path {
            if !inserted && word.span.start >= self.cursor {
                output.push_str(pending);
                inserted = true;
            }
            output.push_str(word.text);
        }
        if !inserted {
            output.push_str(pending);
        }
        output
    }

    pub fn candidates(&self) -> Candidates {
        let end = self.target() + 1;
        let begin = self.syllables[..end]
            .iter()
            .rposition(|key| *key == LITERAL)
            .map_or(0, |index| index + 1)
            .max(end.saturating_sub(MAX_SPAN));
        let mut key = [0; MAX_SPAN * 2];
        let mut choices = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for (index, syllable) in self.syllables[begin..end].iter().enumerate() {
            key[index * 2..index * 2 + 2].copy_from_slice(syllable);
        }
        for start in (begin..end).rev() {
            for (text, _) in dictionary::words(&key[(start - begin) * 2..(end - begin) * 2]) {
                if seen.insert(text) {
                    choices.push(Word {
                        span: start..end,
                        text,
                    });
                }
            }
        }
        let current = self
            .best_path()
            .into_iter()
            .find(|word| word.span.contains(&(end - 1)))
            .and_then(|word| word.character(end - 1));
        if let Some(current) = current {
            if let Some(index) = choices.iter().position(|word| word.text == current.text) {
                choices.remove(index);
            }
            choices.insert(0, current);
        }
        if let Some(index) =
            choices.iter().rposition(|word| {
                !self.fixed.iter().any(|fixed| {
                    fixed.span.end > word.span.start && fixed.span.start < word.span.end
                }) && self
                    .memory
                    .get(self.syllables[word.span.clone()].as_flattened())
                    == Some(word.text)
            })
        {
            choices[..=index].rotate_right(1);
        }
        Candidates {
            words: choices,
            cursor: 0,
            expanded: false,
            clamped_from: None,
        }
    }

    pub fn choose(&mut self, choices: &Candidates, number: Option<usize>) -> bool {
        let index = number.map_or(choices.cursor, |index| {
            candidates::page_start(choices.cursor) + index
        });
        let Some(chosen) = choices.words.get(index) else {
            return false;
        };
        self.record_choice(chosen);
        if chosen.span.len() == 1 {
            let mut fixed = Vec::new();
            for word in self.best_path() {
                if !word.span.contains(&chosen.span.start) {
                    fixed.push(word);
                } else {
                    fixed.extend(word.span.clone().filter_map(|index| word.character(index)));
                }
            }
            self.fixed = fixed;
        }
        self.fixed.retain(|word| {
            word.span.end <= chosen.span.start || word.span.start >= chosen.span.end
        });
        let position = self
            .fixed
            .partition_point(|word| word.span.start < chosen.span.start);
        self.fixed.insert(position, chosen.clone());
        self.cursor = chosen.span.end;
        true
    }

    fn best_path(&self) -> Vec<Word> {
        struct Step {
            score: f64,
            start: usize,
            text: &'static str,
        }

        let len = self.syllables.len();
        let mut path: Vec<Option<Step>> = (0..=len).map(|_| None).collect();
        path[0] = Some(Step {
            score: 0.0,
            start: 0,
            text: "",
        });
        let mut fixed = self.visible_fixed().peekable();
        for start in 0..len {
            let next_fixed = fixed.peek().copied();
            if next_fixed.is_some_and(|word| word.span.end <= start) {
                fixed.next();
            }
            let Some(step) = &path[start] else {
                continue;
            };
            let score = step.score;
            let limit = match fixed.peek() {
                Some(word) if word.span.start == start => {
                    path[word.span.end] = Some(Step {
                        score,
                        start,
                        text: word.text,
                    });
                    continue;
                }
                Some(word) => (start + MAX_SPAN).min(word.span.start),
                None => (start + MAX_SPAN).min(len),
            };
            let limit = if self.pending.is_empty() || start >= self.cursor {
                limit
            } else {
                limit.min(self.cursor)
            };
            let mut key = [0; MAX_SPAN * 2];
            for (index, syllable) in self.syllables[start..limit].iter().enumerate() {
                key[index * 2..index * 2 + 2].copy_from_slice(syllable);
                let end = start + index + 1;
                let reading = &key[..(index + 1) * 2];
                let learned = if self.auto_select && index > 0 {
                    self.memory.get(reading).map(|text| (text, 0.0))
                } else {
                    None
                };
                if let Some((text, weight)) = learned.or_else(|| dictionary::words(reading).next())
                {
                    let score = score + weight;
                    if path[end]
                        .as_ref()
                        .is_none_or(|previous| score > previous.score)
                    {
                        path[end] = Some(Step { score, start, text });
                    }
                }
            }
        }
        let mut result = Vec::new();
        let mut end = len;
        while end != 0 {
            let step = path[end].as_ref().expect("每個音節皆有字典候選");
            result.push(Word {
                span: step.start..end,
                text: step.text,
            });
            end = step.start;
        }
        result.reverse();
        if self.auto_select {
            self.rerank(&mut result);
        }
        result
    }

    fn rerank(&self, words: &mut [Word]) {
        let mut fixed = self.visible_fixed().peekable();
        for i in 0..words.len() {
            let word = &words[i];
            if fixed.next_if(|f| f.span == word.span).is_some() {
                continue;
            }
            let left = i.checked_sub(1).map(|j| words[j].text).unwrap_or_default();
            let right = words.get(i + 1).map(|w| w.text).unwrap_or_default();
            let key = self.syllables[word.span.clone()].as_flattened();
            if let Some(text) = self
                .memory
                .get(key)
                .or_else(|| crate::context::select(key, left, right))
            {
                words[i].text = text;
            }
        }
    }

    fn visible_fixed(&self) -> impl Iterator<Item = &Word> {
        self.fixed.iter().filter(|word| {
            self.pending.is_empty()
                || self.cursor <= word.span.start
                || self.cursor >= word.span.end
        })
    }
}

impl Word {
    fn character(&self, index: usize) -> Option<Self> {
        if self.text.chars().count() != self.span.len() {
            return None;
        }
        let mut chars = self.text.char_indices().skip(index - self.span.start);
        let (start, _) = chars.next()?;
        let end = chars.next().map_or(self.text.len(), |(start, _)| start);
        Some(Self {
            span: index..index + 1,
            text: &self.text[start..end],
        })
    }
}

#[test]
fn grid_needs_a_second_column_and_clamps_incomplete_columns() {
    use crate::{candidates::GridAction, keys::*};
    let word = Word {
        span: 0..1,
        text: "字",
    };
    let mut list = Candidates {
        words: vec![word.clone(); 9],
        cursor: 8,
        expanded: false,
        clamped_from: None,
    };
    assert!(list.grid_action(RIGHT, false, false).is_none());
    list.words.push(word);
    let open = list.grid_action(RIGHT, false, false).unwrap();
    list.navigate_grid(open);
    assert!(list.expanded);
    assert_eq!(list.cursor, 8);
    list.navigate_grid(GridAction::Forward);
    assert_eq!(list.cursor, 9);
    list.navigate_grid(GridAction::Forward);
    assert_eq!(list.cursor, 9);
    list.navigate_grid(GridAction::Back);
    assert_eq!(list.cursor, 8);

    list.words.resize(29, list.words[0].clone());
    list.navigate_grid(GridAction::Forward);
    list.navigate_grid(GridAction::Forward);
    assert_eq!(list.cursor, 26);
    list.navigate_grid(GridAction::Forward);
    assert_eq!(list.cursor, 28);
    list.navigate_grid(GridAction::Back);
    assert!(list.expanded);
    assert_eq!(list.cursor, 26);
    list.navigate_grid(GridAction::Forward);
    list.move_choice(candidates::Move::Back);
    list.navigate_grid(GridAction::Back);
    assert_eq!(list.cursor, 18);
}

fn utf16_offset(path: &[Word], syllable: usize, round_up: bool) -> usize {
    let mut offset = 0;
    for word in path {
        if syllable >= word.span.end {
            offset += word.text.encode_utf16().count();
            continue;
        }
        if syllable > word.span.start {
            let chars = word.text.chars();
            offset += if chars.clone().count() == word.span.len() {
                chars
                    .take(syllable - word.span.start)
                    .map(char::len_utf16)
                    .sum()
            } else if round_up {
                word.text.encode_utf16().count()
            } else {
                0
            };
        }
        break;
    }
    offset
}
