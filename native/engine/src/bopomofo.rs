const CONSONANTS: &str = "ㄅㄆㄇㄈㄉㄊㄋㄌㄍㄎㄏㄐㄑㄒㄓㄔㄕㄖㄗㄘㄙ";
const MEDIALS: &str = "ㄧㄨㄩ";
const FINALS: &str = "ㄚㄛㄜㄝㄞㄟㄠㄡㄢㄣㄤㄥㄦ";
const COMPONENTS: [(&[u8], &str, u16); 3] = [
    (b"1qaz2wsxedcrfv5tgbyhn", CONSONANTS, 1),
    (b"ujm", MEDIALS, 22),
    (b"8ik,9ol.0p;/-", FINALS, 88),
];
const TONE_WEIGHT: u16 = 1232;

pub fn component(key: u8) -> Option<(usize, u16)> {
    COMPONENTS
        .iter()
        .enumerate()
        .find_map(|(group, (keys, _, _))| {
            keys.iter()
                .position(|&item| item == key)
                .map(|index| (group, index as u16 + 1))
        })
}

pub fn tone(key: u8) -> Option<u16> {
    b" 6347"
        .iter()
        .position(|&item| item == key)
        .map(|index| index as u16)
}

pub fn symbol(group: usize, value: u16) -> char {
    COMPONENTS[group]
        .1
        .chars()
        .nth(usize::from(value - 1))
        .unwrap()
}

pub fn symbol_text(symbol: char) -> &'static str {
    let symbols = [CONSONANTS, MEDIALS, FINALS];
    let (text, start) = symbols
        .iter()
        .find_map(|text| text.find(symbol).map(|start| (*text, start)))
        .expect("待組字只能包含注音符號");
    &text[start..start + symbol.len_utf8()]
}

#[derive(Default)]
pub struct Syllable {
    strokes: Vec<(usize, u16)>,
}

impl Syllable {
    pub fn is_empty(&self) -> bool {
        self.strokes.is_empty()
    }

    pub fn insert(&mut self, group: usize, value: u16) {
        self.strokes.retain(|&(existing, _)| existing != group);
        self.strokes.push((group, value));
    }

    pub fn pop(&mut self) -> bool {
        self.strokes.pop().is_some()
    }

    pub fn clear(&mut self) {
        self.strokes.clear();
    }

    pub fn reading(&self) -> String {
        (0..COMPONENTS.len())
            .filter_map(|group| {
                self.strokes
                    .iter()
                    .find(|&&(item, _)| item == group)
                    .map(|&(_, value)| symbol(group, value))
            })
            .collect()
    }

    pub fn key(&self, tone: u16) -> [u8; 2] {
        let order = self
            .strokes
            .iter()
            .fold(tone * TONE_WEIGHT, |order, &(group, value)| {
                order + value * COMPONENTS[group].2
            });
        encode(order)
    }
}

fn encode(order: u16) -> [u8; 2] {
    [(order % 79) as u8 + 48, (order / 79) as u8 + 48]
}
