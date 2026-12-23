use super::{Composition, Word, LITERAL, MAX_SPAN};
use crate::{context, dictionary};
use std::borrow::Cow;

const WIDTH: usize = 8;
// 每列以三個 UTF-16 碼元及計數各占 16 位，短鍵補前導零，依鍵排序。
const GRAMS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/grams.bin"));
const ROWS: usize = include!(concat!(env!("OUT_DIR"), "/grams.len"));

fn count(key: u64) -> f64 {
    let row = |i: usize| {
        let start = 4 + 8 * i;
        u64::from_le_bytes(GRAMS[start..start + 8].try_into().unwrap())
    };
    let mut lo = 0;
    let mut hi = ROWS;
    while lo < hi {
        let mid = (lo + hi) / 2;
        let entry = row(mid);
        match (entry >> 16).cmp(&key) {
            std::cmp::Ordering::Equal => return (entry as u16) as f64,
            std::cmp::Ordering::Less => lo = mid + 1,
            std::cmp::Ordering::Greater => hi = mid,
        }
    }
    0.0
}

const TOTAL: f64 = u32::from_le_bytes([GRAMS[0], GRAMS[1], GRAMS[2], GRAMS[3]]) as f64;

#[derive(Default, Clone, Copy)]
struct Tail {
    pair: u64,
    pair_count: f64,
    last_count: f64,
}

impl Tail {
    fn push(&mut self, ch: char) -> f64 {
        let c = ch as u64;
        if !(0x4e00..=0x9fff).contains(&c) {
            *self = Self::default();
            return -5.0;
        }
        let frequency = count(c);
        let mut p = (frequency + 0.5) / TOTAL;
        let pair = ((self.pair & 0xffff) << 16) | c;
        let mut pair_count = 0.0;
        if self.last_count > 0.0 {
            pair_count = count(pair);
            let smooth = 15.0 * self.last_count.sqrt();
            p = (pair_count + smooth * p) / (self.last_count + smooth);
            if self.pair_count > 0.0 {
                let triple = count((self.pair << 16) | c);
                let smooth = 6.0 * self.pair_count.sqrt();
                p = (triple + smooth * p) / (self.pair_count + smooth);
            }
        }
        self.pair = pair;
        self.pair_count = pair_count;
        self.last_count = frequency;
        p.log10()
    }
}

struct Step {
    word: Word,
    score: f64,
    parent: usize,
    tail: Tail,
}

fn retain_best(beam: &mut Vec<Step>, next: Step) {
    let pos = beam.partition_point(|s| s.score >= next.score);
    if pos >= WIDTH {
        return;
    }
    if let Some(i) = beam.iter().position(|s| s.tail.pair == next.tail.pair) {
        if i < pos {
            return;
        }
        beam.remove(i);
    }
    beam.insert(pos, next);
    beam.truncate(WIDTH);
}

fn association(ch: char, anchors: &[(char, f64)]) -> f64 {
    let n = count(ch as u64);
    if !(5.0..3000.0).contains(&n) {
        return 0.0;
    }
    let mut best = 0.0f64;
    for &(other, freq) in anchors {
        if ch == other {
            continue;
        }
        let key = (u64::from(b'~') << 32) | ((ch.min(other) as u64) << 16) | ch.max(other) as u64;
        let joint = count(key);
        best = best.max(joint / (2.0 + 8.0 * n * freq / TOTAL));
    }
    best.max(1.0).log10()
}

impl Composition {
    pub(super) fn decode(&self, seed: &[Word], use_fixed: bool) -> Vec<Word> {
        let len = self.syllables.len();
        let mut anchors: Vec<_> = self
            .history
            .chars()
            .chain(seed.iter().flat_map(|w| w.text.chars()))
            .filter(|ch| ('一'..='鿿').contains(ch))
            .collect();
        anchors.sort_unstable();
        anchors.dedup();
        let anchors: Vec<_> = anchors
            .into_iter()
            .map(|ch| (ch, count(ch as u64)))
            .filter(|(_, n)| (5.0..3000.0).contains(n))
            .collect();
        let mut tail = Tail::default();
        let prefix = self
            .history
            .char_indices()
            .rev()
            .nth(1)
            .map_or(0, |(i, _)| i);
        let context = &self.history[prefix..];
        for ch in context.chars() {
            tail.push(ch);
        }
        let mut beams: Vec<Vec<Step>> = (0..=len).map(|_| Vec::new()).collect();
        beams[0].push(Step {
            word: Word {
                span: 0..0,
                text: Cow::Owned(context.to_owned()),
            },
            score: 0.0,
            parent: 0,
            tail,
        });
        let mut locked = seed
            .iter()
            .filter(|w| {
                self.syllables[w.span.start] == LITERAL
                    || use_fixed && self.fixed.iter().any(|f| f.span == w.span)
                    || self
                        .memory
                        .get(self.syllables[w.span.clone()].as_flattened())
                        .is_some()
            })
            .peekable();
        for start in 0..len {
            if beams[start].is_empty() {
                continue;
            }
            let (past, future) = beams.split_at_mut(start + 1);
            let mut extend = |word: Word, weight: f64| {
                let mut base = weight * 0.55;
                for ch in word.text.chars() {
                    base += 0.45 * association(ch, &anchors);
                }
                let dest = &mut future[word.span.end - start - 1];
                for (parent, step) in past[start].iter().enumerate() {
                    let left = &step.word.text;
                    let before = &past[step.word.span.start][step.parent].word.text;
                    let mut score = step.score + base;
                    if start > 0 {
                        score += context::cue(before, left, &word.text);
                    }
                    if word.span.end == len {
                        score += context::cue(left, &word.text, "");
                    }
                    let mut tail = step.tail;
                    for ch in word.text.chars() {
                        score += tail.push(ch);
                    }
                    retain_best(
                        dest,
                        Step {
                            word: word.clone(),
                            parent,
                            score,
                            tail,
                        },
                    );
                }
            };
            if let Some(word) = locked.next_if(|w| w.span.start == start) {
                extend(word.clone(), 0.0);
                continue;
            }
            let mut limit = locked
                .peek()
                .map_or(len, |w| w.span.start)
                .min(start + MAX_SPAN);
            if !self.pending.is_empty() && start < self.cursor {
                limit = limit.min(self.cursor);
            }
            for end in start + 1..=limit {
                let keys = self.syllables[start..end].as_flattened();
                for (text, weight) in dictionary::words(keys).take(WIDTH) {
                    if text.chars().count() == end - start {
                        extend(
                            Word {
                                span: start..end,
                                text: Cow::Borrowed(text),
                            },
                            weight,
                        );
                    }
                }
            }
        }
        let mut result = Vec::new();
        let (mut end, mut index) = (len, 0);
        while end > 0 {
            let Some(step) = beams[end].get(index) else {
                return seed.to_vec();
            };
            result.push(step.word.clone());
            index = step.parent;
            end = step.word.span.start;
        }
        result.reverse();
        result
    }
}

#[test]
fn decoded_segments_use_exact_tones_and_never_append_readings() {
    for keys in [br"\O:W".as_slice(), b"9>WB", b"0]18a\\", b"gcGs8K"] {
        let composition = Composition {
            auto_select: true,
            history: "今天我想".into(),
            syllables: keys.as_chunks::<2>().0.to_vec(),
            ..Composition::default()
        };
        let path = composition.best_path();
        let mut offset = 0;
        for word in path {
            assert_eq!(word.span.start, offset);
            assert_eq!(word.span.len(), word.text.chars().count());
            let sounds = composition.syllables[word.span.clone()].as_flattened();
            assert!(dictionary::words(sounds).any(|(text, _)| text == word.text));
            offset = word.span.end;
        }
        assert_eq!(offset * 2, keys.len());
    }
}
