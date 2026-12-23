use crate::{
    composition::Candidates,
    keys::{DOWN, LEFT, PAGE_DOWN, PAGE_UP, RIGHT, TAB, UP},
};
use std::fmt::Write;

pub const PAGE_SIZE: usize = 9;
const GRID_SIZE: usize = PAGE_SIZE * 3;

pub enum GridAction {
    Expand,
    Back,
    Forward,
    Previous,
    Next,
}

impl Candidates {
    pub fn grid_action(&self, vk: u16, shift: bool, horizontal: bool) -> Option<GridAction> {
        if self.words.len() <= PAGE_SIZE {
            return None;
        }
        let (back, forward) = if horizontal {
            (UP, DOWN)
        } else {
            (LEFT, RIGHT)
        };
        if !self.expanded {
            return (vk == TAB || (vk == forward && !shift)).then_some(GridAction::Expand);
        }
        match vk {
            _ if vk == back => Some(GridAction::Back),
            TAB if shift => Some(GridAction::Back),
            _ if vk == forward || vk == TAB => Some(GridAction::Forward),
            PAGE_UP => Some(GridAction::Previous),
            PAGE_DOWN => Some(GridAction::Next),
            _ => None,
        }
    }

    fn grid_start(&self) -> usize {
        self.cursor - self.cursor % GRID_SIZE
    }

    pub fn move_choice(&mut self, direction: Move) {
        let before = self.cursor;
        move_cursor(&mut self.cursor, self.words.len(), direction);
        if self.cursor != before {
            self.clamped_from = None;
            self.moved = true;
        }
    }

    pub fn navigate_grid(&mut self, action: GridAction) {
        let before = self.cursor;
        let start = self.grid_start();
        match action {
            GridAction::Expand => self.expanded = true,
            GridAction::Back if self.cursor < PAGE_SIZE => self.expanded = false,
            GridAction::Back => {
                self.cursor = self.clamped_from.take().unwrap_or(self.cursor - PAGE_SIZE);
            }
            GridAction::Forward => {
                if page_start(self.cursor) + PAGE_SIZE < self.words.len() {
                    let next = self.cursor + PAGE_SIZE;
                    self.clamped_from = (next >= self.words.len()).then_some(self.cursor);
                    self.cursor = next.min(self.words.len() - 1);
                }
            }
            GridAction::Previous => {
                self.clamped_from = None;
                self.cursor = start.saturating_sub(GRID_SIZE);
            }
            GridAction::Next => {
                if start + GRID_SIZE < self.words.len() {
                    self.clamped_from = None;
                    self.cursor = start + GRID_SIZE;
                }
            }
        }
        self.moved |= self.cursor != before;
    }

    pub fn append(&self, out: &mut String) {
        if self.expanded {
            out.push_str("\n\x1eGRID");
            let start = self.grid_start();
            let end = (start + GRID_SIZE).min(self.words.len());
            append_rows(out, &self.words[start..end], self.cursor - start, |word| {
                word.text.clone()
            });
        } else {
            append_page(out, &self.words, self.cursor, |word| word.text.clone());
        }
    }
}

#[derive(Clone, Copy)]
pub enum Move {
    Back,
    Forward,
    PreviousPage,
    NextPage,
}

pub fn move_cursor(cursor: &mut usize, len: usize, direction: Move) {
    *cursor = match direction {
        Move::Back => cursor.saturating_sub(1),
        Move::Forward => *cursor + 1,
        Move::PreviousPage => cursor.saturating_sub(PAGE_SIZE),
        Move::NextPage => *cursor + PAGE_SIZE,
    }
    .min(len.saturating_sub(1));
}

pub fn page_start(cursor: usize) -> usize {
    cursor - cursor % PAGE_SIZE
}

pub fn append_page<T, S: std::fmt::Display>(
    out: &mut String,
    choices: &[T],
    cursor: usize,
    label: impl FnMut(&T) -> S,
) {
    let start = page_start(cursor).min(choices.len());
    let end = (start + PAGE_SIZE).min(choices.len());
    append_rows(out, &choices[start..end], cursor - start, label);
}

fn append_rows<T, S: std::fmt::Display>(
    out: &mut String,
    choices: &[T],
    cursor: usize,
    mut label: impl FnMut(&T) -> S,
) {
    for (index, entry) in choices.iter().enumerate() {
        let marker = if index == cursor { '▶' } else { ' ' };
        write!(
            out,
            "\n{marker} {}. {}",
            index % PAGE_SIZE + 1,
            label(entry)
        )
        .unwrap();
    }
}
