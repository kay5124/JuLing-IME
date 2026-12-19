use std::collections::BTreeMap;

pub fn decode(key: &str) -> Option<String> {
    if key.is_empty() || key.len() % 2 != 0 || !key.bytes().all(|b| (48..=126).contains(&b)) {
        return None;
    }
    let mut sounds = String::new();
    for pair in key.as_bytes().chunks_exact(2) {
        let n = usize::from(pair[0] - 48) + 79 * usize::from(pair[1] - 48);
        for (symbols, component) in [
            ("ㄅㄆㄇㄈㄉㄊㄋㄌㄍㄎㄏㄐㄑㄒㄓㄔㄕㄖㄗㄘㄙ", n % 22),
            ("ㄧㄨㄩ", n / 22 % 4),
            ("ㄚㄛㄜㄝㄞㄟㄠㄡㄢㄣㄤㄥㄦ", n / 88 % 14),
        ] {
            if component != 0 {
                sounds.push(symbols.chars().nth(component - 1)?);
            }
        }
    }
    Some(sounds)
}

pub fn compile(input: &str) -> Result<BTreeMap<&str, String>, &'static str> {
    let mut best = BTreeMap::new();
    for row in input.lines() {
        let (key, values) = row.split_once('\t').ok_or("缺少讀音欄位")?;
        let sounds = decode(key).ok_or("無效的注音編碼")?;
        let mut tokens = values.split_ascii_whitespace();
        while let Some(word) = tokens.next() {
            let score: f64 = tokens.next().ok_or("缺少詞頻")?.parse().map_err(|_| "無效詞頻")?;
            if score > -8.0 && word.chars().count() <= 6 {
                let current = best.entry(word).or_insert((-8.0, String::new()));
                if score > current.0 {
                    *current = (score, sounds.clone());
                }
            }
        }
    }
    let mut result = BTreeMap::new();
    for (&word, (_, sounds)) in &best {
        let mut combined = String::new();
        for ch in word.chars() {
            let mut utf8 = [0; 4];
            let Some((_, part)) = best.get(&*ch.encode_utf8(&mut utf8)) else { break };
            combined.push_str(part);
        }
        if word.chars().count() == 1 || &combined != sounds {
            result.insert(word, sounds.clone());
        }
    }
    Ok(result)
}

#[cfg(not(test))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::io::{self, Read, Write};
    let mut input = String::new();
    io::stdin().read_to_string(&mut input)?;
    let mut out = io::BufWriter::new(io::stdout().lock());
    for (word, sounds) in compile(&input)? {
        writeln!(out, "{word}\t{sounds}")?;
    }
    out.flush()?;
    Ok(())
}
