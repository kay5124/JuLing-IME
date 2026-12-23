use std::{borrow::Cow, ops::Range};

mod decoder;

use crate::{
    bopomofo::Syllable,
    candidates,
    context::Choice,
    dictionary::{self, Prediction, MAX_SPAN},
    Preedit,
};

const LITERAL: [u8; 2] = [0, 0];
const PHRASE_SLOTS: usize = 4;
const ASCII: &str = " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~";

#[derive(Clone)]
pub struct Word {
    span: Range<usize>,
    pub text: Cow<'static, str>,
}

pub struct Candidates {
    pub words: Vec<Word>,
    pub cursor: usize,
    pub expanded: bool,
    pub moved: bool,
    pub clamped_from: Option<usize>,
}

#[derive(Default)]
pub struct Composition {
    pub memory: crate::memory::Memory,
    pub auto_select: bool,
    pub pending: Syllable,
    pub history: String,
    syllables: Vec<[u8; 2]>,
    fixed: Vec<Word>,
    selected: Vec<Word>,
    cursor: usize,
    path: std::sync::OnceLock<Vec<Word>>,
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

    pub fn can_choose_symbol(&self) -> bool {
        self.pending.is_empty() && self.symbol_choices().is_some()
    }

    fn symbol_choices(&self) -> Option<Vec<Word>> {
        let target = self.target();
        if self.syllables.get(target) != Some(&LITERAL) {
            return None;
        }
        let current = self.fixed.iter().find(|word| word.span.start == target)?;
        let group = crate::keys::related_symbols(&current.text)?;
        let others = group
            .split_inclusive(|_: char| true)
            .filter(|symbol| *symbol != current.text)
            .map(|symbol| Word {
                span: current.span.clone(),
                text: Cow::Borrowed(symbol),
            });
        Some(std::iter::once(current.clone()).chain(others).collect())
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
        self.invalidate();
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
                text: Cow::Borrowed(text),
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
                let text: String = path[i..].iter().map(|word| word.text.as_ref()).collect();
                let keys = &self.syllables[start..];
                let mut items = dictionary::completed(&text, keys);
                if !items.is_empty() && self.memory.has_choices() {
                    items.sort_by_cached_key(|item| {
                        let mut full = keys.as_flattened().to_vec();
                        full.extend_from_slice(item.append.as_flattened());
                        self.memory.get(&full) != Some(item.text.as_ref())
                    });
                }
                if let Some(preferred) = self.memory.get_cow(keys.as_flattened()) {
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
                let prefix: String = path[..i].iter().map(|w| w.text.as_ref()).collect();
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
            prefix.insert_str(0, &word.text);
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
        self.invalidate();
        self.selected.retain(|word| {
            word.span.end <= chosen.span.start || word.span.start >= chosen.span.end
        });
        if self.memory.enabled && self.syllables[chosen.span.start] != LITERAL {
            self.selected.push(chosen.clone());
        }
    }

    pub fn reload_memory(&mut self, memory: crate::memory::Memory) {
        self.invalidate();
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
        if self.selected.is_empty() {
            return None;
        }
        let committed = self.best_path();
        let mut selected: Vec<Word> = std::mem::take(&mut self.selected);
        selected.sort_by_key(|word| word.span.start);
        let mut choices: Vec<(Vec<u8>, Cow<'static, str>)> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut push_choice = |span: Range<usize>, text: Cow<'static, str>| {
            if span.is_empty()
                || span.len() > MAX_SPAN
                || self.syllables[span.clone()].contains(&LITERAL)
            {
                return;
            }
            let key = self.syllables[span].as_flattened().to_vec();
            if seen.insert((key.clone(), text.clone())) {
                choices.push((key, text));
            }
        };

        for word in &selected {
            push_choice(word.span.clone(), word.text.clone());
        }

        // 將相鄰手動選字（如 句 + 翎）合併記成自訂詞，避免下次再被字典詞（如 巨靈）覆蓋。
        let mut run_start = 0;
        while run_start < selected.len() {
            let mut run_end = run_start;
            while run_end + 1 < selected.len()
                && selected[run_end].span.end == selected[run_end + 1].span.start
                && !self.syllables[selected[run_start].span.start..selected[run_end + 1].span.end]
                    .contains(&LITERAL)
                && selected[run_end + 1].span.end - selected[run_start].span.start <= MAX_SPAN
            {
                run_end += 1;
            }
            if run_end > run_start {
                let span = selected[run_start].span.start..selected[run_end].span.end;
                let text: String = selected[run_start..=run_end]
                    .iter()
                    .map(|word| word.text.as_ref())
                    .collect();
                push_choice(span, Cow::Owned(text));
            }
            run_start = run_end + 1;
        }

        // 若手動選字拆開了原本字典會自動選出的多字詞（例如只改其中一字、另一字沿用記憶），
        // 也記住該區間實際送出的組合詞。
        let unfixed = self.best_path_inner(false);
        for word in unfixed {
            if word.span.len() < 2 || word.span.len() > MAX_SPAN {
                continue;
            }
            if !selected
                .iter()
                .any(|s| s.span.start < word.span.end && s.span.end > word.span.start)
            {
                continue;
            }
            let covered: Vec<&Word> = committed
                .iter()
                .filter(|c| c.span.start >= word.span.start && c.span.end <= word.span.end)
                .collect();
            let covered_len: usize = covered.iter().map(|c| c.span.len()).sum();
            if covered_len == word.span.len() {
                let text: String = covered.iter().map(|c| c.text.as_ref()).collect();
                if text != word.text.as_ref() {
                    push_choice(word.span, Cow::Owned(text));
                }
            }
        }

        let mut update = self.memory.learn(choices.into_iter())?;
        if self.auto_select {
            let corrections = self.contextual_corrections(&selected, &committed);
            if let Some(later) = self.memory.learn(corrections.into_iter()) {
                update.merge(later);
            }
        }
        Some(update)
    }

    /// 前後文會蓋過這次手選時，連同前後詞一起記，同一句才沿用，不影響其他句子。
    fn contextual_corrections(
        &self,
        selected: &[Word],
        committed: &[Word],
    ) -> Vec<(Vec<u8>, Cow<'static, str>)> {
        let replayed = self.best_path_inner(false);
        let mut corrections = Vec::new();
        for word in selected {
            if text_in(&replayed, &word.span).as_deref() == Some(word.text.as_ref()) {
                continue;
            }
            let neighbour = |found: Option<&Word>| {
                found
                    .filter(|w| self.syllables[w.span.start] != LITERAL)
                    .map(|w| w.span.clone())
            };
            let before = neighbour(committed.iter().find(|w| w.span.end == word.span.start));
            let after = neighbour(committed.iter().find(|w| w.span.start == word.span.end));
            let span =
                before.map_or(word.span.start, |s| s.start)..after.map_or(word.span.end, |s| s.end);
            if span == word.span || span.len() > MAX_SPAN {
                continue;
            }
            if let Some(text) = text_in(committed, &span) {
                corrections.push((
                    self.syllables[span].as_flattened().to_vec(),
                    Cow::Owned(text),
                ));
            }
        }
        corrections
    }

    pub fn insert_component(&mut self, group: usize, value: u16) {
        if self.cursor < self.syllables.len() {
            self.invalidate();
        }
        self.pending.insert(group, value);
    }

    pub fn finish_syllable(&mut self, tone: u16) -> bool {
        let key = self.pending.key(tone);
        if !dictionary::has_reading(&key) {
            return false;
        }
        self.pending.clear();
        self.invalidate();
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
        self.invalidate();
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
            output.push_str(&word.text);
        }
        if !inserted {
            output.push_str(pending);
        }
        output
    }

    pub fn candidates(&self) -> Candidates {
        if let Some(words) = self.symbol_choices() {
            return Candidates {
                words,
                cursor: 0,
                expanded: false,
                moved: false,
                clamped_from: None,
            };
        }
        let target = self.target();
        let path = self.best_path();
        let mut displayed = path
            .iter()
            .find(|word| word.span.contains(&target))
            .expect("選字位置必須在組字中")
            .clone();
        let mut phrases = Vec::new();
        let mut singles = Vec::new();
        let mut symbols = Vec::new();
        let mut crossing = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for start in (target + 1).saturating_sub(MAX_SPAN)..=target {
            for end in target + 1..=self.syllables.len().min(start + MAX_SPAN) {
                let span = start..end;
                let keys = &self.syllables[span.clone()];
                if keys.contains(&LITERAL) {
                    break;
                }
                let reading = keys.as_flattened();
                let preferred = self.memory.get_cow(reading);
                let current = text_in(&path, &span);
                let crossing_boundary = path.iter().any(|word| {
                    word.span.start < start && start < word.span.end && word.span.end < end
                        || start < word.span.start && word.span.start < end && end < word.span.end
                });
                let options = preferred
                    .iter()
                    .cloned()
                    .chain(dictionary::words(reading).map(|(text, _)| Cow::Borrowed(text)));
                for text in options {
                    if !seen.insert((start, end, text.clone())) {
                        continue;
                    }
                    let showing = current.as_deref() == Some(text.as_ref());
                    let remembered = preferred.as_ref() == Some(&text);
                    let rank = if showing {
                        1
                    } else if remembered {
                        2
                    } else {
                        3
                    };
                    let word = Word {
                        span: span.clone(),
                        text,
                    };
                    if span.len() == 1 {
                        singles.push((rank, word));
                    } else if word.text.chars().count() != span.len() {
                        symbols.push(word);
                    } else if crossing_boundary {
                        crossing.push(word);
                    } else {
                        if showing
                            && span.len() > displayed.span.len()
                            && span
                                .clone()
                                .all(|i| self.fixed.iter().any(|w| w.span.contains(&i)))
                        {
                            displayed = word.clone();
                        }
                        phrases.push((rank, word));
                    }
                }
            }
        }
        singles.sort_by_key(|(rank, _)| *rank);
        phrases.sort_by_key(|(rank, word)| {
            (
                word.span != displayed.span,
                *rank,
                std::cmp::Reverse(word.span.len()),
            )
        });
        let same = |word: &Word| word.span == displayed.span && word.text == displayed.text;
        singles.retain(|(_, word)| !same(word));
        phrases.retain(|(_, word)| !same(word));
        symbols.retain(|word| !same(word));
        let slots = PHRASE_SLOTS - usize::from(displayed.span.len() > 1);
        let mut choices = vec![displayed];
        let mut phrases = phrases.into_iter().map(|(_, word)| word);
        choices.extend(phrases.by_ref().take(slots));
        choices.extend(singles.into_iter().map(|(_, word)| word));
        choices.extend(symbols);
        if choices.len() >= candidates::PAGE_SIZE {
            choices.extend(phrases);
            choices.extend(crossing);
        }
        Candidates {
            words: choices,
            cursor: 0,
            expanded: false,
            moved: false,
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
        let mut path = self.best_path();
        let mut fixed = Vec::new();
        for word in &path {
            if word.span.end <= chosen.span.start || word.span.start >= chosen.span.end {
                if self.fixed.iter().any(|w| w.span == word.span) {
                    fixed.push(word.clone());
                }
            } else {
                fixed.extend(word.span.clone().filter_map(|index| word.character(index)));
            }
        }
        self.record_choice(chosen);
        self.fixed = fixed;
        self.fixed.retain(|word| {
            word.span.end <= chosen.span.start || word.span.start >= chosen.span.end
        });
        let position = self
            .fixed
            .partition_point(|word| word.span.start < chosen.span.start);
        if chosen.text.chars().count() == chosen.span.len() {
            self.fixed.splice(
                position..position,
                chosen.span.clone().filter_map(|i| chosen.character(i)),
            );
        } else {
            self.fixed.insert(position, chosen.clone());
        }
        self.cursor = chosen.span.end;
        if index == 0 {
            let first = path.partition_point(|word| word.span.end <= chosen.span.start);
            let end = path.partition_point(|word| word.span.start < chosen.span.end);
            if path[first].span.start != chosen.span.start
                || path[end - 1].span.end != chosen.span.end
            {
                return true;
            }
            let selected = self.fixed[position..]
                .iter()
                .take_while(|word| word.span.start < chosen.span.end);
            path.splice(first..end, selected.cloned());
            self.path.get_or_init(|| path);
        }
        true
    }

    pub fn invalidate(&mut self) {
        self.path.take();
    }

    fn best_path(&self) -> Vec<Word> {
        self.path.get_or_init(|| self.best_path_inner(true)).clone()
    }

    fn best_path_inner(&self, use_fixed: bool) -> Vec<Word> {
        struct Step {
            score: f64,
            start: usize,
            text: Cow<'static, str>,
        }

        let len = self.syllables.len();
        let mut path: Vec<Option<Step>> = (0..=len).map(|_| None).collect();
        path[0] = Some(Step {
            score: 0.0,
            start: 0,
            text: Cow::Borrowed(""),
        });
        let fixed_words: Vec<&Word> = if use_fixed {
            self.visible_fixed().collect()
        } else {
            self.visible_fixed()
                .filter(|word| self.syllables[word.span.start] == LITERAL)
                .collect()
        };
        let mut fixed = fixed_words.into_iter().peekable();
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
                        text: word.text.clone(),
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
                    self.memory.get_cow(reading).map(|text| {
                        let (_, weight) = dictionary::segment(reading.as_chunks::<2>().0);
                        (text, weight + crate::context::PREFERENCE)
                    })
                } else {
                    None
                };
                if let Some((text, weight)) = learned.or_else(|| {
                    dictionary::words(reading)
                        .next()
                        .map(|(text, weight)| (Cow::Borrowed(text), weight))
                }) {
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
                text: step.text.clone(),
            });
            end = step.start;
        }
        result.reverse();
        if self.auto_select {
            self.rerank(&mut result, use_fixed);
            return self.decode(&result, use_fixed);
        }
        result
    }

    fn rerank(&self, words: &mut Vec<Word>, use_fixed: bool) {
        let fixed_words: Vec<&Word> = if use_fixed {
            self.visible_fixed().collect()
        } else {
            self.visible_fixed()
                .filter(|word| self.syllables[word.span.start] == LITERAL)
                .collect()
        };
        let mut fixed = fixed_words.into_iter().peekable();
        let mut i = 0;
        while i < words.len() {
            let span = words[i].span.clone();
            if fixed.next_if(|f| f.span == span).is_some() {
                i += 1;
                continue;
            }
            let neighbour = |index: Option<usize>| {
                index
                    .and_then(|index| words.get(index))
                    .filter(|word| self.syllables[word.span.start] != LITERAL)
                    .map_or("", |word| word.text.as_ref())
            };
            let left = neighbour(i.checked_sub(1));
            let right = neighbour(Some(i + 1));
            let keys = &self.syllables[span.clone()];
            let Some(remembered) = self.memory.get_cow(keys.as_flattened()) else {
                if let Some(text) = crate::context::select(keys.as_flattened(), left, right) {
                    words[i].text = Cow::Borrowed(text);
                }
                i += 1;
                continue;
            };
            let beside_handpicked = self
                .selected
                .iter()
                .any(|word| word.span.end == span.start || word.span.start == span.end);
            match crate::context::weigh(keys, &remembered, left, right, beside_handpicked) {
                Choice::Remembered => {
                    words[i].text = remembered;
                    i += 1;
                }
                Choice::Natural(pieces) => {
                    let next = i + pieces.len();
                    words.splice(
                        i..=i,
                        pieces.into_iter().map(|(piece, text)| Word {
                            span: span.start + piece.start..span.start + piece.end,
                            text: Cow::Borrowed(text),
                        }),
                    );
                    i = next;
                }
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

fn text_in(path: &[Word], span: &Range<usize>) -> Option<String> {
    span.clone()
        .map(|index| {
            path.iter()
                .find(|word| word.span.contains(&index))?
                .character(index)
                .map(|word| word.text)
        })
        .collect()
}

impl Word {
    fn character(&self, index: usize) -> Option<Self> {
        if self.text.chars().count() != self.span.len() {
            return None;
        }
        let mut chars = self.text.char_indices().skip(index - self.span.start);
        let (start, _) = chars.next()?;
        let end = chars.next().map_or(self.text.len(), |(start, _)| start);
        let text = match &self.text {
            Cow::Borrowed(s) => Cow::Borrowed(&s[start..end]),
            Cow::Owned(s) => Cow::Owned(s[start..end].to_owned()),
        };
        Some(Self {
            span: index..index + 1,
            text,
        })
    }
}

#[test]
fn grid_needs_a_second_column_and_clamps_incomplete_columns() {
    use crate::{candidates::GridAction, keys::*};
    let word = Word {
        span: 0..1,
        text: Cow::Borrowed("字"),
    };
    let mut list = Candidates {
        words: vec![word.clone(); 9],
        cursor: 8,
        expanded: false,
        moved: false,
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
