use std::ops::Range;

use crate::{
    bopomofo::Syllable,
    candidates,
    dictionary::{self, MAX_SPAN},
    Preedit,
};

#[derive(Clone)]
pub struct Word {
    span: Range<usize>,
    pub text: &'static str,
}

pub struct Candidates {
    pub words: Vec<Word>,
    pub cursor: usize,
}

#[derive(Default)]
pub struct Composition {
    pub auto_select: bool,
    pub pending: Syllable,
    syllables: Vec<[u8; 2]>,
    fixed: Vec<Word>,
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
        self.has_completed() && self.pending.is_empty()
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
        self.fixed.retain_mut(|word| {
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
        let end = self.cursor.max(1);
        let begin = end.saturating_sub(MAX_SPAN);
        let mut key = [0; MAX_SPAN * 2];
        let mut choices = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for (index, syllable) in self.syllables[begin..end].iter().enumerate() {
            key[index * 2..index * 2 + 2].copy_from_slice(syllable);
        }
        for start in begin..end {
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
            .find(|word| word.span.end == end);
        if let Some(current) = current {
            if let Some(index) = choices.iter().position(|word| word.text == current.text) {
                choices.remove(index);
            }
            choices.insert(0, current);
        }
        Candidates {
            words: choices,
            cursor: 0,
        }
    }

    pub fn choose(&mut self, choices: &Candidates, number: Option<usize>) -> bool {
        let index = number.map_or(choices.cursor, |index| {
            candidates::page_start(choices.cursor) + index
        });
        let Some(chosen) = choices.words.get(index) else {
            return false;
        };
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
                if let Some((text, weight)) = dictionary::words(&key[..(index + 1) * 2]).next() {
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
        if self.auto_select && result.len() > 1 {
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
            if let Some(text) = crate::context::select(key, left, right) {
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
