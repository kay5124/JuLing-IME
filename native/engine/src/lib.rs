mod bopomofo;
mod candidates;
mod composition;
mod context;
mod conversion;
mod dictionary;
mod keys;
pub mod library;
mod phrases;
mod storage;

pub use storage::{
    read_auto_select, read_full_width, read_mode, save_auto_select, save_full_width, save_mode,
};

use std::path::PathBuf;

use candidates::Move;
use composition::{Candidates, Composition};
use keys::*;
use phrases::Picker;

enum Action {
    Toggle,
    Width,
    OpenPicker,
    Escape,
    Clear,
    Backspace,
    Commit,
    OpenCandidates,
    Choose(Option<usize>),
    MoveChoice(Move),
    MoveComposition(bool),
    SwitchQuery,
    SwitchFilter(bool),
    Search(char),
    Component(usize, u16),
    Tone(u16),
    Punctuation(&'static str),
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
    composition: Composition,
    candidates: Option<Candidates>,
    phrases: Option<Picker>,
    notice: Option<String>,
}

impl Engine {
    pub fn new(dir: PathBuf) -> Self {
        let (simplified, mut notice) = match storage::read_mode(&dir) {
            Ok(mode) => (mode, None),
            Err(_) => (false, Some("無法讀取句翎簡繁設定".into())),
        };
        let full_width = read_full_width(&dir).unwrap_or_else(|_| {
            notice = Some("無法讀取標點設定".into());
            false
        });
        let auto_select = storage::read_auto_select(&dir).unwrap_or_else(|_| {
            notice = Some("無法讀取自動選字設定".into());
            false
        });
        let mut composition = Composition::default();
        composition.auto_select = auto_select;
        Self {
            dir,
            simplified,
            full_width,
            composition,
            candidates: None,
            phrases: None,
            notice,
        }
    }

    pub fn wants(&self, vk: u16, shift: bool, ctrl: bool) -> bool {
        self.action(vk, shift, ctrl).is_some()
    }

    pub fn can_switch_language(&self) -> bool {
        self.phrases.is_none() && self.candidates.is_none() && self.composition.pending.is_empty()
    }

    pub fn press(&mut self, vk: u16, shift: bool, ctrl: bool) -> Option<String> {
        let action = self.action(vk, shift, ctrl)?;
        self.notice = None;
        match action {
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
                if self.candidates.take().is_none() {
                    self.composition.pending.clear();
                }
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
                }
            }
            Action::Commit => return Some(self.commit(None)),
            Action::Punctuation(text) => return Some(self.commit(Some(text))),
            Action::OpenCandidates => self.candidates = Some(self.composition.candidates()),
            Action::Choose(number) => {
                if let Some(picker) = &self.phrases {
                    let text = picker.choose(number, self.simplified)?;
                    self.phrases = None;
                    return Some(text);
                }
                if let Some(choices) = &self.candidates {
                    if self.composition.choose(choices, number) {
                        self.candidates = None;
                    }
                }
            }
            Action::MoveChoice(direction) => {
                if let Some(picker) = &mut self.phrases {
                    picker.move_cursor(direction);
                } else if let Some(choices) = &mut self.candidates {
                    candidates::move_cursor(&mut choices.cursor, choices.words.len(), direction);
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
        self.composition = Composition::default();
        self.composition.auto_select = auto_select;
        self.candidates = None;
        self.phrases = None;
        self.notice = None;
    }

    pub fn view(&self) -> String {
        if let Some(picker) = &self.phrases {
            let mut view = picker.view(self.simplified);
            self.append_notice(&mut view);
            return view;
        }
        let mut view = self.composition.display();
        if let Some(choices) = &self.candidates {
            candidates::append_page(&mut view, &choices.words, choices.cursor, |word| word.text);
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
        if self.composition.is_empty() {
            return self.view();
        }
        let mut popup = String::new();
        if let Some(choices) = &self.candidates {
            candidates::append_page(&mut popup, &choices.words, choices.cursor, |word| word.text);
            if !popup.is_empty() {
                popup.remove(0);
            }
        }
        self.append_notice(&mut popup);
        popup
    }

    pub fn simplified(&self) -> bool {
        self.simplified
    }

    pub fn refresh_mode(&mut self) {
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
            self.candidates = None;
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

    fn commit(&mut self, punctuation: Option<&str>) -> String {
        if !self.composition.pending.is_empty() {
            self.composition.finish_syllable(0);
        }
        let mut text = self.composition.display();
        if let Some(punctuation) = punctuation {
            text.push_str(punctuation);
        }
        self.clear();
        conversion::output(&text, self.simplified).into_owned()
    }

    fn action(&self, vk: u16, shift: bool, ctrl: bool) -> Option<Action> {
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
            return ascii
                .and_then(|key| punctuation(key, true, self.full_width))
                .map(Action::Punctuation);
        }
        if vk == ESC {
            if self.candidates.is_some() || !self.composition.pending.is_empty() {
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
        if self.candidates.is_some() {
            return match vk {
                ENTER | SPACE => Some(Action::Choose(None)),
                BACKSPACE => Some(Action::Backspace),
                _ => movement(vk).map(Action::MoveChoice).or_else(|| {
                    candidate_number(vk, shift).map(|number| Action::Choose(Some(number)))
                }),
            };
        }
        match vk {
            BACKSPACE if active => return Some(Action::Backspace),
            ENTER if active => return Some(Action::Commit),
            DOWN | SPACE if self.composition.can_choose() => return Some(Action::OpenCandidates),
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
        let key = ascii?;
        if !shift {
            if let Some((group, value)) = bopomofo::component(key) {
                return Some(Action::Component(group, value));
            }
            if let Some(tone) = bopomofo::tone(key) {
                return (!self.composition.pending.is_empty()).then_some(Action::Tone(tone));
            }
        }
        punctuation(key, false, self.full_width).map(Action::Punctuation)
    }
}
