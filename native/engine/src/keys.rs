use crate::candidates::Move;

pub const BACKSPACE: u16 = 0x08;
pub const TAB: u16 = 0x09;
pub const ENTER: u16 = 0x0D;
pub const ESC: u16 = 0x1B;
pub const SPACE: u16 = 0x20;
pub const PAGE_UP: u16 = 0x21;
pub const PAGE_DOWN: u16 = 0x22;
pub const LEFT: u16 = 0x25;
pub const UP: u16 = 0x26;
pub const RIGHT: u16 = 0x27;
pub const DOWN: u16 = 0x28;
pub const SEMICOLON: u16 = 0xBA;

pub fn movement(vk: u16) -> Option<Move> {
    match vk {
        LEFT | UP => Some(Move::Back),
        RIGHT | DOWN => Some(Move::Forward),
        PAGE_UP => Some(Move::PreviousPage),
        PAGE_DOWN => Some(Move::NextPage),
        _ => None,
    }
}

pub fn candidate_number(vk: u16, shift: bool) -> Option<usize> {
    if shift {
        return None;
    }
    match vk {
        0x31..=0x39 => Some(usize::from(vk - 0x31)),
        0x61..=0x69 => Some(usize::from(vk - 0x61)),
        _ => None,
    }
}

pub fn ascii(vk: u16, shift: bool) -> Option<u8> {
    let (plain, shifted) = match vk {
        0x30..=0x39 => (vk as u8, b")!@#$%^&*("[usize::from(vk - 0x30)]),
        0x41..=0x5A => ((vk as u8).to_ascii_lowercase(), vk as u8),
        SPACE => (b' ', b' '),
        SEMICOLON => (b';', b':'),
        0xBB => (b'=', b'+'),
        0xBC => (b',', b'<'),
        0xBD => (b'-', b'_'),
        0xBE => (b'.', b'>'),
        0xBF => (b'/', b'?'),
        0xC0 => (b'`', b'~'),
        0xDB => (b'[', b'{'),
        0xDC => (b'\\', b'|'),
        0xDD => (b']', b'}'),
        0xDE => (b'\'', b'"'),
        _ => return None,
    };
    Some(if shift { shifted } else { plain })
}

const SYMBOL_GROUPS: [&str; 14] = [
    "「『（《〈【〔〖｛［([{<",
    "」』）》〉】〕〗｝］)]}>",
    "，、。；：？！．·,.;:?!",
    "“”‘’〝〞\"'`",
    "—…－＿─│–-_",
    "＋－×÷＝≠≈±+=",
    "／＼｜/\\|",
    "～~",
    "︿﹀︽︾^",
    "＃#",
    "＄$￥€",
    "％%‰",
    "＆&＠@",
    "＊*※★☆●○◎",
];

pub fn related_symbols(text: &str) -> Option<&'static str> {
    let mut chars = text.chars();
    let symbol = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    SYMBOL_GROUPS
        .into_iter()
        .find(|group| group.contains(symbol))
}

pub fn punctuation(key: u8, ctrl: bool, full: bool) -> Option<&'static str> {
    use crate::dictionary::words;

    if key.is_ascii_alphanumeric() || key.is_ascii_whitespace() {
        return None;
    }
    let ch = char::from(key);
    if ctrl {
        let (mark, _) = words(format!("_ctrl_punctuation_{ch}").as_bytes()).next()?;
        return Some(match (full, mark) {
            (false, "，") => ",",
            (false, "。") => ".",
            (false, "？") => "?",
            (false, "；") => ";",
            (false, "！") => "!",
            (false, "、") => "\\",
            _ => mark,
        });
    }
    let prefix = if full {
        "_punctuation"
    } else {
        "_half_punctuation"
    };
    words(format!("{prefix}_Standard_{ch}").as_bytes())
        .next()
        .or_else(|| words(format!("{prefix}_{ch}").as_bytes()).next())
        .map(|(word, _)| word)
}
