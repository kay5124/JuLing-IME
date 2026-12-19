use std::fmt::Write;

pub const PAGE_SIZE: usize = 9;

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
    mut label: impl FnMut(&T) -> S,
) {
    let start = page_start(cursor);
    for (index, entry) in choices.iter().skip(start).take(PAGE_SIZE).enumerate() {
        let marker = if start + index == cursor { '▶' } else { ' ' };
        write!(out, "\n{marker} {}. {}", index + 1, label(entry)).unwrap();
    }
}
