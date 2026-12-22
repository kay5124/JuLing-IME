use std::{borrow::Cow, cmp::Ordering};

use crate::candidates::PAGE_SIZE;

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
const PREDICTIONS: Index = Index {
    offsets: include_bytes!(concat!(env!("OUT_DIR"), "/predictions.offsets")),
    data: include_bytes!(concat!(env!("OUT_DIR"), "/predictions.data")),
};

#[derive(Clone)]
pub struct Prediction {
    pub text: Cow<'static, str>,
    pub replace: usize,
    pub append: &'static [[u8; 2]],
}

fn indexed_predictions(key: &str) -> impl Iterator<Item = (&'static str, &'static [[u8; 2]])> {
    let mut tokens = PREDICTIONS
        .get(key.as_bytes())
        .unwrap_or_default()
        .split_ascii_whitespace();
    std::iter::from_fn(move || Some((tokens.next()?, tokens.next()?.as_bytes().as_chunks::<2>().0)))
}

fn continuations<'a>(text: &str, keys: &'a [[u8; 2]]) -> impl Iterator<Item = Prediction> + 'a {
    let built_in = indexed_predictions(&format!("{text}+"));
    let original = indexed_predictions(&format!("{text}:"))
        .filter_map(move |(word, sounds)| Some((word, sounds.strip_prefix(keys)?)));
    built_in
        .chain(original)
        .map(move |(word, append)| Prediction {
            text: Cow::Borrowed(word),
            replace: keys.len(),
            append,
        })
}

fn extend_distinct(
    items: &mut Vec<Prediction>,
    mut candidates: impl Iterator<Item = Prediction>,
    limit: usize,
) {
    while items.len() < limit {
        let Some(item) = candidates.next() else { break };
        if !items.iter().any(|p| p.text == item.text) {
            items.push(item);
        }
    }
}

fn matches_readings(word: &str, keys: &[[u8; 2]]) -> bool {
    word.chars().zip(keys).all(|(ch, key)| {
        let mut buf = [0; 4];
        let character = ch.encode_utf8(&mut buf);
        WORDS.get(key).is_some_and(|values| {
            values
                .split_ascii_whitespace()
                .step_by(2)
                .any(|w| w == character)
        })
    })
}

pub fn remembered(keys: &[u8], word: &str) -> Option<&'static str> {
    if let Some((text, _)) = words(keys).find(|(text, _)| *text == word) {
        return Some(text);
    }
    let (prefix, _) = word.char_indices().next_back()?;
    let sounds = keys.as_chunks::<2>().0;
    if prefix == 0 || sounds.len() != word.chars().count() {
        return None;
    }
    let (text, _) = indexed_predictions(&format!("{}+", &word[..prefix]))
        .find(|(text, tail)| *text == word && sounds.ends_with(tail))?;
    matches_readings(text, sounds).then_some(text)
}

pub fn valid_memory_entry(keys: &[u8], word: &str) -> bool {
    if remembered(keys, word).is_some() {
        return true;
    }
    if keys.is_empty() || keys.len() > MAX_SPAN * 2 || !keys.len().is_multiple_of(2) {
        return false;
    }
    let sounds = keys.as_chunks::<2>().0;
    sounds.len() == word.chars().count() && matches_readings(word, sounds)
}

pub fn completed(text: &str, keys: &[[u8; 2]]) -> Vec<Prediction> {
    if keys.is_empty() || text.chars().count() != keys.len() {
        return Vec::new();
    }
    let mut alternatives = words(keys.as_flattened())
        .filter(|&(word, _)| {
            word != text
                && word.chars().count() == keys.len()
                && !word.contains(|c: char| c.is_ascii())
                && (keys.len() == 1 || matches_readings(word, keys))
        })
        .map(|(word, _)| Prediction {
            text: Cow::Borrowed(word),
            replace: keys.len(),
            append: &[],
        });
    let mut items = Vec::new();
    extend_distinct(&mut items, alternatives.by_ref(), 3);
    let homophones = items.len();
    let mut direct = continuations(text, keys);
    items.extend(direct.next());
    if keys.len() > 1 {
        for i in 0..homophones {
            items.extend(continuations(&items[i].text, keys).next());
        }
    }
    extend_distinct(&mut items, direct.chain(alternatives), PAGE_SIZE);
    items
}

pub fn predict(prefix: &str, pending: &str) -> Vec<Prediction> {
    let mut matches = Vec::new();
    if pending.is_empty() {
        return matches;
    }
    let offsets: Vec<_> = prefix
        .char_indices()
        .rev()
        .take(5)
        .map(|(i, _)| i)
        .collect();
    for start in offsets.into_iter().rev().chain([prefix.len()]) {
        let key = format!("{}:{pending}", &prefix[start..]);
        for (word, keys) in indexed_predictions(&key) {
            if !matches.iter().any(|item: &Prediction| item.text == word) {
                matches.push(Prediction {
                    text: Cow::Borrowed(word),
                    replace: 0,
                    append: keys,
                });
                if matches.len() == PAGE_SIZE {
                    return matches;
                }
            }
        }
    }
    matches
}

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

pub fn segment(keys: &[[u8; 2]]) -> (Vec<std::ops::Range<usize>>, f64) {
    let mut best = vec![(f64::NEG_INFINITY, 0); keys.len() + 1];
    best[0].0 = 0.0;
    for start in 0..keys.len() {
        for end in start + 1..=keys.len().min(start + MAX_SPAN) {
            if let Some((_, weight)) = words(keys[start..end].as_flattened()).next() {
                let score = best[start].0 + weight;
                if score > best[end].0 {
                    best[end] = (score, start);
                }
            }
        }
    }
    let mut spans = Vec::new();
    let mut end = keys.len();
    while end > 0 {
        let start = best[end].1;
        spans.push(start..end);
        end = start;
    }
    spans.reverse();
    (spans, best[keys.len()].0)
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
    fn predictions_use_the_longest_local_context_and_keep_readings() {
        let items = predict("🙂我在中", "ㄍ");
        assert!(items.iter().any(|item| item.text == "國"));
        assert!(!predict("", "ㄓ").is_empty());
        assert!(predict("中", "").is_empty());
        assert!(items.len() <= 9);
        for item in items {
            assert_eq!(item.text.chars().count(), item.append.len());
            assert!(words(item.append.as_flattened()).any(|(word, _)| word == item.text));
        }
    }

    #[test]
    fn duplicate_homophones_only_occupy_one_slot() {
        let choices = completed("平城", b"EM=M".as_chunks::<2>().0);
        assert_eq!(choices.iter().filter(|item| item.text == "平成").count(), 1);
    }

    #[test]
    fn completed_choices_preserve_readings_and_replace_only_the_input() {
        for (text, sounds, expected, suffix) in [
            ("你好", r"\O:W", "妳好嗎", "Zo"),
            ("你好", r"\O:W", "你好請問", "0]Vj"),
            ("請稍等", "0]18a\\", "請稍等一下", "u?L`"),
            ("謝謝您", "gcGs8K", "謝謝您的耐心", "nqSd_;"),
            ("中國", "9>WB", "中國大陸", "|_S_"),
        ] {
            let keys = sounds.as_bytes().as_chunks::<2>().0;
            let items = completed(text, keys);
            let selected = items.iter().find(|p| p.text == expected).unwrap();
            assert_eq!(selected.append.as_flattened(), suffix.as_bytes());
            for item in items {
                assert_eq!(item.replace, keys.len());
                assert_eq!(item.text.chars().count(), keys.len() + item.append.len());
                for (ch, key) in item.text.chars().zip(keys.iter().chain(item.append)) {
                    assert!(
                        words(key).any(|(word, _)| word == ch.to_string()),
                        "{} {ch}",
                        item.text
                    );
                }
            }
        }
    }

    #[test]
    fn embeds_full_dictionary_and_escaped_reading_keys() {
        assert!(WORDS.offsets.len() / 4 > 130_000);
        assert_eq!(words(b"_5").next().unwrap().0, "拍");
        assert_eq!(words(b"_\\").next().unwrap().0, "猛");
        assert_eq!(words(b"_punctuation_Standard_\"").next().unwrap().0, "；");
        assert_eq!(title_reading("稍候"), "ㄕㄠㄏㄡ");
    }
}
