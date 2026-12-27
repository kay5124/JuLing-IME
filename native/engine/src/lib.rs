mod bopomofo;
mod candidates;
mod composition;
mod context;
mod conversion;
mod dictionary;
mod keys;
pub mod library;
mod memory;
pub use memory::{clear_memory, read_memory, save_memory};
mod phrases;
mod storage;

pub use storage::{
    read_auto_select, read_full_width, read_horizontal, read_mode, save_auto_select,
    save_full_width, save_horizontal, save_mode,
};

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use candidates::Move;
use composition::{Candidates, Composition};
use dictionary::Prediction;
use keys::*;
use phrases::Picker;

const MIXED_INPUT_FILE: &str = "mixed-input.txt";
const PREDICTION_FILE: &str = "prediction.txt";
const HISTORY_LIMIT: usize = 64;

pub fn read_mixed_input(dir: &Path) -> std::io::Result<bool> {
    storage::read_switch(dir, MIXED_INPUT_FILE)
}

pub fn read_prediction(dir: &Path) -> std::io::Result<bool> {
    storage::read_switch(dir, PREDICTION_FILE)
}

pub fn save_mixed_input(dir: &Path, value: bool) -> std::io::Result<()> {
    read_mixed_input(dir)?;
    storage::save_switch(dir, MIXED_INPUT_FILE, value)
}

pub fn save_prediction(dir: &Path, value: bool) -> std::io::Result<()> {
    read_prediction(dir)?;
    storage::save_switch(dir, PREDICTION_FILE, value)
}

pub fn is_zhuyin_tone_pair(previous: u16, next: u16) -> bool {
    let Some(next) = ascii(next, false) else {
        return false;
    };
    next != b' '
        && bopomofo::tone(next).is_some()
        && ascii(previous, false)
            .is_some_and(|key| bopomofo::component(key).is_some() || bopomofo::tone(key).is_some())
}

enum Action {
    Toggle,
    Width,
    OpenPicker,
    Escape,
    Clear,
    Backspace,
    Commit,
    OpenCandidates,
    OpenPredictions,
    SwitchEnglish,
    InsertAscii(u8),
    Choose(Option<usize>),
    MoveChoice(Move),
    Grid(candidates::GridAction),
    MoveComposition(bool),
    SwitchQuery,
    SwitchFilter(bool),
    Search(char),
    Component(usize, u16),
    Tone(u16),
    Punctuation(&'static str),
    Ignore,
}

/// Composition text and its half-open selection in UTF-16 code units.
/// A collapsed selection denotes the insertion caret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preedit {
    pub text: String,
    pub start: usize,
    pub end: usize,
}

pub struct Engine {
    dir: PathBuf,
    simplified: bool,
    full_width: bool,
    horizontal: bool,
    mixed_input: bool,
    prediction: bool,
    english_segment: bool,
    composition: Composition,
    candidates: Option<Candidates>,
    predictions: OnceLock<Vec<Prediction>>,
    prediction_cursor: Option<usize>,
    phrases: Option<Picker>,
    notice: Option<String>,
    writer: Option<memory::Writer>,
    private: bool,
}

impl Engine {
    pub fn new(dir: PathBuf) -> Self {
        let (simplified, mut notice) = match storage::read_mode(&dir) {
            Ok(mode) => (mode, None),
            Err(_) => (false, Some("無法讀取句翎簡繁設定".into())),
        };
        let full_width = read_full_width(&dir).unwrap_or_else(|_| {
            notice = Some("無法讀取標點設定".into());
            true
        });
        let horizontal = read_horizontal(&dir).unwrap_or_else(|_| {
            notice = Some("無法讀取候選排列設定".into());
            false
        });
        let auto_select = storage::read_auto_select(&dir).unwrap_or_else(|_| {
            notice = Some("無法讀取自動選字設定".into());
            false
        });
        let mut composition = Composition::default();
        composition.memory = memory::Memory::load(&dir);
        composition.auto_select = auto_select;
        let mixed_input = load_switch(&dir, MIXED_INPUT_FILE, "混打", &mut notice);
        let prediction = load_switch(&dir, PREDICTION_FILE, "預測", &mut notice);
        Self {
            dir,
            simplified,
            full_width,
            horizontal,
            mixed_input,
            prediction,
            english_segment: false,
            composition,
            candidates: None,
            predictions: OnceLock::new(),
            prediction_cursor: None,
            phrases: None,
            notice,
            writer: None,
            private: false,
        }
    }

    /// 私密期間打過的句子整句都不學，直到這句送出或清掉。
    /// 句子打到一半才轉為私密時，前文留到這句結束才清，已顯示的字和預測清單不會中途改變。
    pub fn set_private(&mut self, private: bool) {
        if private && self.composition.is_empty() {
            self.composition.history.clear();
        }
        self.private = private || (self.private && !self.composition.is_empty());
    }

    pub fn wants(&self, vk: u16, shift: bool, ctrl: bool) -> bool {
        self.action(vk, shift, ctrl).is_some()
    }

    pub fn can_switch_language(&self) -> bool {
        self.phrases.is_none()
            && self.candidates.is_none()
            && self.prediction_cursor.is_none()
            && self.composition.pending.is_empty()
    }

    pub fn press(&mut self, vk: u16, shift: bool, ctrl: bool) -> Option<String> {
        self.resume_typing(vk, shift, ctrl);
        let action = self.action(vk, shift, ctrl)?;
        if matches!(action, Action::Tone(_)) && self.composition.pending.is_empty() {
            return None;
        }
        self.notice = None;
        if !matches!(
            action,
            Action::Choose(_)
                | Action::MoveChoice(_)
                | Action::Grid(_)
                | Action::OpenPredictions
                | Action::Escape
                | Action::Toggle
                | Action::Width
                | Action::Ignore
        ) {
            self.reset_predictions();
        }
        match action {
            Action::Ignore => {}
            Action::Toggle => self.toggle(),
            Action::Width => self.toggle_width(),
            Action::OpenPicker => {
                self.clear();
                match Picker::open(&self.dir, self.simplified) {
                    Ok(picker) => self.phrases = Some(picker),
                    Err(message) => self.notice = Some(message),
                }
            }
            Action::Escape => {
                if self.prediction_cursor.is_none() && self.candidates.take().is_none() {
                    self.composition.pending.clear();
                    self.composition.invalidate();
                    if self.composition.is_empty() {
                        self.composition.history.clear();
                    }
                }
                self.dismiss_predictions();
            }
            Action::Clear => self.clear(),
            Action::Backspace => {
                if let Some(picker) = &mut self.phrases {
                    if !picker.backspace(self.simplified) {
                        self.phrases = None;
                    }
                } else {
                    self.candidates = None;
                    self.composition.backspace();
                    if self.composition.is_empty() {
                        self.english_segment = false;
                        self.composition.history.clear();
                    }
                }
            }
            Action::Commit => return Some(self.commit(None)),
            // 還沒組字時，標點和大寫英文沒有要跟著改的字，直接送出。
            Action::Punctuation(text) if self.composition.is_empty() => {
                return Some(self.commit(Some(text)));
            }
            Action::InsertAscii(key) if self.composition.is_empty() => {
                return Some(self.commit(Some(char::from(key).encode_utf8(&mut [0; 4]))));
            }
            Action::Punctuation(text) => {
                self.composition.finish_before_ascii();
                self.composition.insert_literal(text);
            }
            Action::OpenCandidates => self.candidates = Some(self.composition.candidates()),
            Action::OpenPredictions => self.prediction_cursor = Some(0),
            Action::SwitchEnglish => {
                self.composition.finish_before_ascii();
                self.english_segment = !self.english_segment;
            }
            Action::InsertAscii(key) => {
                self.composition.finish_before_ascii();
                self.composition.insert_ascii(key);
            }
            Action::Choose(number) => {
                if let Some(picker) = &self.phrases {
                    let text = picker.choose(number, self.simplified)?;
                    self.phrases = None;
                    return Some(text);
                }
                let current = memory::Memory::read(&self.dir).unwrap_or_default();
                if current.generation != self.composition.memory.generation
                    || current.enabled != self.memory_enabled()
                {
                    self.composition
                        .reload_memory(memory::Memory::load(&self.dir));
                }
                if let Some(cursor) = self.prediction_cursor {
                    let index = number.unwrap_or(cursor);
                    if let Some(item) = self.available_predictions().get(index).cloned() {
                        self.composition.adopt_prediction(item);
                        self.dismiss_predictions();
                    }
                } else if let Some(choices) = &self.candidates {
                    if self.composition.choose(choices, number) {
                        self.candidates = None;
                        self.dismiss_predictions();
                    }
                }
            }
            Action::Grid(action) => {
                if let Some(choices) = &mut self.candidates {
                    choices.navigate_grid(action);
                }
            }
            Action::MoveChoice(direction) => {
                if let Some(picker) = &mut self.phrases {
                    picker.move_cursor(direction);
                } else if let Some(mut cursor) = self.prediction_cursor {
                    let len = self.available_predictions().len();
                    candidates::move_cursor(&mut cursor, len, direction);
                    self.prediction_cursor = Some(cursor);
                } else if let Some(choices) = &mut self.candidates {
                    choices.move_choice(direction);
                }
            }
            Action::MoveComposition(forward) => self.composition.move_cursor(forward),
            Action::SwitchFilter(forward) => {
                if let Some(picker) = &mut self.phrases {
                    picker.switch_filter(forward, self.simplified);
                }
            }
            Action::SwitchQuery => {
                if let Some(picker) = &mut self.phrases {
                    picker.switch_query(self.simplified);
                }
            }
            Action::Search(ch) => {
                if let Some(picker) = &mut self.phrases {
                    picker.push(ch, self.simplified);
                }
            }
            Action::Component(group, value) => self.composition.insert_component(group, value),
            Action::Tone(tone) => {
                if !self.composition.finish_syllable(tone) {
                    self.notice = Some("找不到這個注音".into());
                }
            }
        }
        None
    }

    pub fn clear(&mut self) {
        let auto_select = self.composition.auto_select;
        let memory = std::mem::take(&mut self.composition.memory);
        self.composition = Composition::default();
        self.composition.memory = memory;
        self.composition.auto_select = auto_select;
        self.candidates = None;
        self.reset_predictions();
        self.english_segment = false;
        self.phrases = None;
        self.notice = None;
        self.private = false;
    }

    pub fn view(&self) -> String {
        if let Some(picker) = &self.phrases {
            let mut view = picker.view(self.simplified);
            self.append_notice(&mut view);
            return view;
        }
        let mut view = self.composition.display();
        if let Some(choices) = &self.candidates {
            choices.append(&mut view);
        } else if let Some(cursor) = self.prediction_cursor {
            self.append_predictions(&mut view, cursor);
        }
        self.append_notice(&mut view);
        view
    }

    pub fn preedit(&self) -> Option<Preedit> {
        if self.composition.is_empty() {
            return None;
        }
        let choice = self
            .candidates
            .as_ref()
            .and_then(|choices| choices.words.get(choices.cursor));
        Some(self.composition.preedit(choice))
    }

    pub fn inline_popup(&self) -> String {
        self.popup_text(true)
    }

    pub fn popup_text(&self, inline: bool) -> String {
        if self.composition.is_empty() {
            return self.view();
        }
        let mut popup = if inline {
            String::new()
        } else {
            self.composition.display()
        };
        if let Some(choices) = &self.candidates {
            choices.append(&mut popup);
        } else if let Some(cursor) = self.prediction_cursor {
            self.append_predictions(&mut popup, cursor);
        } else if self.notice.is_none() {
            for item in self.available_predictions() {
                popup.push_str("\n⇥ ");
                popup.push_str(&item.text);
            }
        }
        if popup.starts_with('\n') {
            popup.remove(0);
        }
        self.append_notice(&mut popup);
        popup
    }

    fn append_predictions(&self, view: &mut String, cursor: usize) {
        candidates::append_page(view, self.available_predictions(), cursor, |item| {
            item.text.clone()
        });
    }

    pub fn simplified(&self) -> bool {
        self.simplified
    }

    pub fn refresh_mode(&mut self) {
        self.reload_memory();
        self.mixed_input = load_switch(&self.dir, MIXED_INPUT_FILE, "混打", &mut self.notice);
        self.prediction = load_switch(&self.dir, PREDICTION_FILE, "預測", &mut self.notice);
        if !self.mixed_input {
            self.english_segment = false;
        }
        if !self.prediction {
            self.reset_predictions();
        }
        match read_horizontal(&self.dir) {
            Ok(value) => self.horizontal = value,
            Err(_) => self.notice = Some("無法讀取候選排列設定".into()),
        }
        match read_full_width(&self.dir) {
            Ok(value) => self.full_width = value,
            Err(_) => self.notice = Some("無法讀取標點設定".into()),
        }
        match storage::read_auto_select(&self.dir) {
            Ok(value) => self.set_auto_select(value),
            Err(_) => self.notice = Some("無法讀取自動選字設定".into()),
        }
        match storage::read_mode(&self.dir) {
            Ok(mode) => self.simplified = mode,
            Err(_) => self.notice = Some("無法讀取句翎簡繁設定".into()),
        }
    }

    fn reload_memory(&mut self) {
        self.composition
            .reload_memory(memory::Memory::load(&self.dir));
        if self.prediction_cursor.is_none() {
            self.predictions.take();
        }
    }

    pub fn memory_enabled(&self) -> bool {
        self.composition.memory.enabled
    }

    pub fn toggle_memory(&mut self) {
        if self.save_switch(save_memory(&self.dir, !self.memory_enabled()), "選字記憶") {
            self.reload_memory();
        }
    }

    pub fn clear_memory(&mut self) {
        if self.save_switch(clear_memory(&self.dir), "清除選字記憶") {
            self.reload_memory();
        }
    }

    pub fn horizontal(&self) -> bool {
        self.horizontal
    }

    pub fn toggle_horizontal(&mut self) {
        if self.save_switch(save_horizontal(&self.dir, !self.horizontal), "候選排列") {
            self.horizontal = !self.horizontal;
        }
    }

    pub fn mixed_input(&self) -> bool {
        self.mixed_input
    }

    pub fn english_segment(&self) -> bool {
        self.english_segment
    }

    pub fn toggle_mixed_input(&mut self) {
        if self.save_switch(save_mixed_input(&self.dir, !self.mixed_input), "混打") {
            self.mixed_input = !self.mixed_input;
            self.english_segment = false;
        }
    }

    pub fn prediction(&self) -> bool {
        self.prediction
    }

    pub fn toggle_prediction(&mut self) {
        if self.save_switch(save_prediction(&self.dir, !self.prediction), "預測") {
            self.prediction = !self.prediction;
            self.reset_predictions();
        }
    }

    fn save_switch(&mut self, result: std::io::Result<()>, label: &str) -> bool {
        if result.is_ok() {
            self.notice = None;
            true
        } else {
            self.notice = Some(format!("無法儲存{label}設定"));
            false
        }
    }

    fn reset_predictions(&mut self) {
        self.predictions.take();
        self.prediction_cursor = None;
    }

    fn dismiss_predictions(&mut self) {
        self.predictions = OnceLock::from(Vec::new());
        self.prediction_cursor = None;
    }

    fn available_predictions(&self) -> &[Prediction] {
        if !self.prediction || self.english_segment || self.composition.is_empty() {
            return &[];
        }
        self.predictions
            .get_or_init(|| self.composition.predictions())
    }

    pub fn full_width(&self) -> bool {
        self.full_width
    }

    pub fn width_label(&self) -> &'static str {
        if self.full_width {
            "全形"
        } else {
            "半形"
        }
    }

    pub fn toggle_width(&mut self) {
        let next = !self.full_width;
        if save_full_width(&self.dir, next).is_ok() {
            self.full_width = next;
            self.notice = None;
        } else {
            self.notice = Some("無法儲存標點設定".into());
        }
    }

    pub fn auto_select(&self) -> bool {
        self.composition.auto_select
    }

    fn set_auto_select(&mut self, value: bool) {
        if self.composition.auto_select != value {
            self.composition.auto_select = value;
            self.composition.history.clear();
            self.composition.invalidate();
            self.candidates = None;
            self.reset_predictions();
        }
    }

    pub fn toggle_auto_select(&mut self) {
        let value = !self.auto_select();
        if storage::save_auto_select(&self.dir, value).is_ok() {
            self.set_auto_select(value);
            self.notice = None;
        } else {
            self.notice = Some("無法儲存自動選字設定".into());
        }
    }

    pub fn toggle(&mut self) {
        let mode = !self.simplified;
        match storage::save_mode(&self.dir, mode) {
            Ok(()) => {
                self.simplified = mode;
                self.notice = None;
                if let Some(picker) = &mut self.phrases {
                    picker.search(mode);
                }
            }
            Err(_) => self.notice = Some("無法儲存句翎簡繁設定".into()),
        }
    }

    fn append_notice(&self, view: &mut String) {
        if let Some(notice) = &self.notice {
            if !view.is_empty() {
                view.push('\n');
            }
            view.push_str(notice);
        }
    }

    pub fn start_memory_writer(&mut self) {
        self.writer.get_or_insert_with(memory::Writer::default);
    }

    fn commit(&mut self, literal: Option<&str>) -> String {
        if !self.composition.pending.is_empty() {
            self.composition.finish_syllable(0);
        }
        let mut text = self.composition.display();
        if !self.private {
            if let Some(update) = self.composition.learn() {
                if let Some(writer) = &mut self.writer {
                    writer.send(&self.dir, update);
                } else {
                    let _ = update.save(&self.dir);
                }
            }
        }
        if let Some(literal) = literal {
            text.push_str(literal);
        }
        let mut history = std::mem::take(&mut self.composition.history);
        if self.private {
            history.clear();
        } else if self.auto_select() {
            history.push_str(&text);
            if let Some((offset, _)) = history.char_indices().rev().nth(HISTORY_LIMIT - 1) {
                history.drain(..offset);
            }
        }
        self.clear();
        self.composition.history = history;
        conversion::output(&text, self.simplified).into_owned()
    }

    /// 選字窗開著時接著打字，先採用目前反白的字再繼續組字。
    fn resume_typing(&mut self, vk: u16, shift: bool, ctrl: bool) {
        if self.candidates.is_none() || self.bound_action(vk, shift, ctrl).is_some() {
            return;
        }
        let choices = self.candidates.take();
        let typing = matches!(
            self.bound_action(vk, shift, ctrl),
            Some(
                Action::Component(..)
                    | Action::Tone(_)
                    | Action::Punctuation(_)
                    | Action::InsertAscii(_)
            )
        );
        let moved = choices.as_ref().is_some_and(|choices| choices.moved);
        if !typing || moved {
            self.candidates = choices;
        }
        if typing && moved {
            self.press(ENTER, false, false);
        }
    }

    /// 組字中的按鍵若放給應用程式，未確認的整段文字會被蓋掉。
    fn action(&self, vk: u16, shift: bool, ctrl: bool) -> Option<Action> {
        self.bound_action(vk, shift, ctrl)
            .or_else(|| (!self.composition.is_empty() && edits_text(vk)).then_some(Action::Ignore))
    }

    fn bound_action(&self, vk: u16, shift: bool, ctrl: bool) -> Option<Action> {
        if vk == SPACE && shift && !ctrl {
            return Some(Action::Width);
        }
        if ctrl && shift && vk == u16::from(b'G') {
            return Some(Action::Toggle);
        }
        let active = !self.composition.is_empty();
        if ctrl && vk == SEMICOLON && !shift {
            return (!active && self.phrases.is_none()).then_some(Action::OpenPicker);
        }
        let ascii = keys::ascii(vk, shift);
        if ctrl {
            if self.phrases.is_some() || self.candidates.is_some() {
                return None;
            }
            if vk == 0xFFBA && !shift {
                return punctuation(b';', true, self.full_width).map(Action::Punctuation);
            }
            return ascii
                .and_then(|key| punctuation(key, true, self.full_width))
                .map(Action::Punctuation);
        }
        if vk == ESC {
            if self.candidates.is_some()
                || self.prediction_cursor.is_some()
                || !self.composition.pending.is_empty()
            {
                return Some(Action::Escape);
            }
            return (active || self.phrases.is_some() || self.notice.is_some())
                .then_some(Action::Clear);
        }
        if let Some(picker) = &self.phrases {
            return match vk {
                TAB => Some(Action::SwitchQuery),
                LEFT | RIGHT if picker.has_filters() => Some(Action::SwitchFilter(vk == RIGHT)),
                ENTER | SPACE => Some(Action::Choose(None)),
                BACKSPACE => Some(Action::Backspace),
                _ if movement(vk).is_some() => movement(vk).map(Action::MoveChoice),
                _ if picker.zhuyin => bopomofo::component(ascii?)
                    .map(|(group, value)| Action::Search(bopomofo::symbol(group, value))),
                _ => candidate_number(vk, shift)
                    .map(|number| Action::Choose(Some(number)))
                    .or_else(|| {
                        ascii
                            .map(|key| key.to_ascii_lowercase())
                            .filter(|&key| phrases::is_code_key(key))
                            .map(|key| Action::Search(char::from(key)))
                    }),
            };
        }
        if let Some(choices) = &self.candidates {
            if let Some(action) = choices.grid_action(vk, shift, self.horizontal) {
                return Some(Action::Grid(action));
            }
            return match vk {
                ENTER | SPACE => Some(Action::Choose(None)),
                BACKSPACE => Some(Action::Backspace),
                _ => movement(vk).map(Action::MoveChoice).or_else(|| {
                    candidate_number(vk, shift).map(|number| Action::Choose(Some(number)))
                }),
            };
        }
        if self.prediction_cursor.is_some() {
            if vk == TAB && !shift {
                return Some(Action::Escape);
            }
            if vk == ENTER {
                return Some(Action::Choose(None));
            }
            if let Some(number) = candidate_number(vk, shift) {
                return Some(Action::Choose(Some(number)));
            }
            if let Some(direction) = movement(vk) {
                return Some(Action::MoveChoice(direction));
            }
        }
        if vk == 0x10 && !shift && self.mixed_input && active {
            return Some(Action::SwitchEnglish);
        }
        if matches!(vk, TAB | UP)
            && !shift
            && self.notice.is_none()
            && !self.available_predictions().is_empty()
        {
            return Some(Action::OpenPredictions);
        }
        if self.english_segment {
            if let Some(key) = ascii {
                return Some(Action::InsertAscii(key));
            }
        }
        if self.mixed_input && shift && ascii.is_some_and(|key| key.is_ascii_uppercase()) {
            return ascii.map(Action::InsertAscii);
        }
        match vk {
            BACKSPACE if active => return Some(Action::Backspace),
            ENTER if active => return Some(Action::Commit),
            DOWN | SPACE if self.composition.can_choose() => return Some(Action::OpenCandidates),
            DOWN if !shift && self.composition.can_choose_symbol() => {
                return Some(Action::OpenCandidates);
            }
            SPACE if active && self.composition.pending.is_empty() => {
                return Some(Action::InsertAscii(b' '));
            }
            LEFT | RIGHT if active && self.composition.pending.is_empty() => {
                return Some(Action::MoveComposition(vk == RIGHT));
            }
            SEMICOLON
                if !shift
                    && self.composition.pending.reading() == "ㄤ"
                    && !self.composition.has_completed() =>
            {
                return Some(Action::OpenPicker);
            }
            _ => {}
        }
        if let Some(key) = keypad(vk).filter(|_| active) {
            return Some(Action::InsertAscii(key));
        }
        let key = ascii?;
        if !shift {
            if let Some((group, value)) = bopomofo::component(key) {
                return Some(Action::Component(group, value));
            }
            if let Some(tone) = bopomofo::tone(key) {
                return (active && (key != b' ' || !self.composition.pending.is_empty()))
                    .then_some(Action::Tone(tone));
            }
        }
        punctuation(key, false, self.full_width).map(Action::Punctuation)
    }
}

fn load_switch(dir: &Path, file: &str, label: &str, notice: &mut Option<String>) -> bool {
    storage::read_switch(dir, file).unwrap_or_else(|_| {
        *notice = Some(format!("無法讀取{label}設定"));
        true
    })
}
