use std::cmp::Ordering;

struct Index {
    offsets: &'static [u8],
    data: &'static [u8],
}

impl Index {
    fn offset(&self, index: usize) -> usize {
        let start = index * 4;
        u32::from_le_bytes(self.offsets[start..start + 4].try_into().unwrap()) as usize
    }

    fn get(&self, key: &[u8]) -> Option<&'static str> {
        let mut lower = 0;
        let mut upper = self.offsets.len() / 4 - 1;
        while lower < upper {
            let middle = lower + (upper - lower) / 2;
            let row = &self.data[self.offset(middle)..self.offset(middle + 1)];
            let split = row.iter().position(|&b| b == b'\t').unwrap();
            match row[..split].cmp(key) {
                Ordering::Less => lower = middle + 1,
                Ordering::Greater => upper = middle,
                Ordering::Equal => return Some(std::str::from_utf8(&row[split + 1..]).unwrap()),
            }
        }
        None
    }
}

const WORDS: Index = Index {
    offsets: include_bytes!(concat!(env!("OUT_DIR"), "/words.offsets")),
    data: include_bytes!(concat!(env!("OUT_DIR"), "/words.data")),
};
const READINGS: Index = Index {
    offsets: include_bytes!(concat!(env!("OUT_DIR"), "/readings.offsets")),
    data: include_bytes!(concat!(env!("OUT_DIR"), "/readings.data")),
};
const CONTEXT: Index = Index {
    offsets: include_bytes!(concat!(env!("OUT_DIR"), "/context.offsets")),
    data: include_bytes!(concat!(env!("OUT_DIR"), "/context.data")),
};

pub fn affinity(a: Option<char>, b: Option<char>) -> f64 {
    let (Some(a), Some(b)) = (a, b) else {
        return 0.0;
    };
    let mut bytes = [0; 8];
    let n = a.encode_utf8(&mut bytes).len();
    let n = n + b.encode_utf8(&mut bytes[n..]).len();
    CONTEXT
        .get(&bytes[..n])
        .and_then(|count| count.parse::<f64>().ok())
        .unwrap_or_default()
        * 0.025
}

pub const MAX_SPAN: usize = include!(concat!(env!("OUT_DIR"), "/max_span.rs"));

pub fn has_reading(key: &[u8]) -> bool {
    WORDS.get(key).is_some()
}

pub fn words(key: &[u8]) -> impl Iterator<Item = (&'static str, f64)> {
    let mut tokens = WORDS.get(key).unwrap_or_default().split_ascii_whitespace();
    std::iter::from_fn(move || Some((tokens.next()?, tokens.next()?.parse().unwrap())))
}

pub fn title_reading(title: &str) -> String {
    let boundaries: Vec<usize> = title
        .char_indices()
        .map(|(start, _)| start)
        .chain(std::iter::once(title.len()))
        .collect();
    let mut sounds = String::new();
    let mut start = 0;
    while start + 1 < boundaries.len() {
        let limit = (start + 6).min(boundaries.len() - 1);
        if let Some((end, reading)) = ((start + 1)..=limit).rev().find_map(|end| {
            READINGS
                .get(&title.as_bytes()[boundaries[start]..boundaries[end]])
                .map(|reading| (end, reading))
        }) {
            sounds.push_str(reading);
            start = end;
        } else {
            start += 1;
        }
    }
    sounds
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embeds_full_dictionary_and_escaped_reading_keys() {
        assert!(WORDS.offsets.len() / 4 > 130_000);
        assert_eq!(words(b"_5").next().unwrap().0, "拍");
        assert_eq!(words(b"_\\").next().unwrap().0, "猛");
        assert_eq!(words(b"_punctuation_Standard_\"").next().unwrap().0, "；");
        assert_eq!(title_reading("稍候"), "ㄕㄠㄏㄡ");
    }
}
