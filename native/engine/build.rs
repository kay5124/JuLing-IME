use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
};

const DICTIONARY: &str = "vendor/McBopomofoWeb/src/McBopomofo/WebData.ts";
const SPECIAL_PREFIXES: [&str; 7] = [
    "_ctrl_",
    "_half_",
    "_kana_",
    "_letter_",
    "_number_",
    "_numpad_",
    "_punctuation_",
];

fn main() {
    println!("cargo:rerun-if-env-changed=JULING_ROOT");
    println!("cargo:rerun-if-changed=LICENSE-McBopomofo.txt");
    println!("cargo:rerun-if-changed=continuations.txt");
    let root = env::var_os("JULING_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../.."));
    let path = root.join(DICTIONARY);
    println!("cargo:rerun-if-changed={}", path.display());
    let source = fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!(
            "無法讀取 {}，請初始化上游詞庫或設定 JULING_ROOT：{error}",
            path.display()
        )
    });
    let data = parse(&source).expect("McBopomofo WebData.ts 詞庫格式錯誤");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    write_grams(&out);
    let readings = reading_index(&data);
    let max_span = data
        .keys()
        .filter(|key| !is_special(key))
        .map(|key| key.len() / 2)
        .max()
        .unwrap();
    fs::write(out.join("max_span.rs"), max_span.to_string()).unwrap();
    write_index(&out, "words", data.iter());
    write_index(&out, "readings", readings.iter());
    write_index(&out, "context", context_index(&data).iter());
    let mut predictions = prediction_index(&data);
    add_continuations(&data, &mut predictions);
    write_index(&out, "predictions", predictions.iter());
}

fn write_grams(out: &Path) {
    println!("cargo:rerun-if-changed=grams.tsv");
    println!("cargo:rerun-if-changed=extra-grams.tsv");
    println!("cargo:rerun-if-changed=LICENSE-Tatoeba.txt");
    println!("cargo:rerun-if-changed=LICENSE-vscode-loc.txt");
    let mut rows = Vec::new();
    let mut total = 0u32;
    let mut endings = BTreeMap::<u64, i32>::new();
    for line in include_str!("grams.tsv")
        .lines()
        .chain(include_str!("extra-grams.tsv").lines())
    {
        let (gram, count) = line.split_once('\t').unwrap();
        let n: u16 = count.parse().unwrap();
        let key = gram.encode_utf16().fold(0u64, |k, c| (k << 16) | c as u64);
        if key <= u16::MAX as u64 {
            total += u32::from(n);
            *endings.entry(key).or_default() += i32::from(n);
        } else if key <= u32::MAX as u64 {
            *endings.entry(key >> 16).or_default() -= i32::from(n);
        }
        rows.push((key << 16) | u64::from(n));
    }
    for (ch, n) in endings {
        if n > 0 {
            rows.push((u64::from(b'$') << 32) | (ch << 16) | n as u64);
        }
    }
    rows.sort_unstable();
    fs::write(out.join("grams.len"), rows.len().to_string()).unwrap();
    let mut bytes = total.to_le_bytes().to_vec();
    for row in rows {
        bytes.extend_from_slice(&row.to_le_bytes());
    }
    bytes.extend_from_slice(include_bytes!("LICENSE-Tatoeba.txt"));
    bytes.extend_from_slice(include_bytes!("LICENSE-vscode-loc.txt"));
    fs::write(out.join("grams.bin"), &bytes).unwrap();
}

fn add_continuations(data: &BTreeMap<String, String>, predictions: &mut BTreeMap<String, String>) {
    let mut syllables = BTreeMap::new();
    for key in data.keys().filter(|key| key.len() == 2) {
        let mut reading = decode(key).unwrap();
        let tone = order(key.as_bytes()[0], key.as_bytes()[1]) / 1232;
        reading.push_str(["", "ˊ", "ˇ", "ˋ", "˙"][tone]);
        syllables.insert(reading, key);
    }
    let mut rules = BTreeMap::new();
    for line in include_str!("continuations.txt").lines() {
        let mut fields = line.split_ascii_whitespace();
        let Some(prefix) = fields.next() else {
            continue;
        };
        let mut endings = Vec::new();
        for field in fields {
            let (text, sounds) = field.split_once('/').expect("接續詞缺少注音");
            assert_eq!(text.chars().count(), sounds.split('-').count(), "{field}");
            let mut keys = String::new();
            for (ch, sound) in text.chars().zip(sounds.split('-')) {
                let key = syllables
                    .get(sound)
                    .unwrap_or_else(|| panic!("未知讀音 {sound}"));
                assert!(
                    contains_word(&data[*key], &ch.to_string()),
                    "詞庫沒有 {ch} 的讀音 {sound}"
                );
                keys.push_str(key);
            }
            endings.push((text, keys));
        }
        assert!(
            rules.insert(prefix, endings).is_none(),
            "重複接續詞 {prefix}"
        );
    }

    // Prediction 借用靜態字串，建置時先把詞尾接續展開成保留前文的完整候選。
    for prefix in rules.keys() {
        let endings = prefix
            .char_indices()
            .find_map(|(i, _)| rules.get(&prefix[i..]).filter(|row| !row.is_empty()))
            .unwrap_or_else(|| panic!("找不到 {prefix} 可接續的詞尾"));
        for (text, keys) in endings {
            let word = format!("{prefix}{text}");
            for (i, (split, _)) in text.char_indices().enumerate() {
                let start = &word[..prefix.len() + split];
                let row = predictions.entry(format!("{start}+")).or_default();
                row.push_str(&format!("{word} {} ", &keys[i * 2..]));
            }
        }
    }
}

fn contains_word(values: &str, word: &str) -> bool {
    values
        .split_ascii_whitespace()
        .step_by(2)
        .any(|candidate| candidate == word)
}

type PredictionRows<'a> = BTreeMap<String, Vec<(f64, &'a str, &'a str)>>;

fn rank_prediction<'a>(
    rows: &mut PredictionRows<'a>,
    key: String,
    weight: f64,
    word: &'a str,
    sounds: &'a str,
) {
    let row = rows.entry(key).or_default();
    if let Some(index) = row.iter().position(|(_, value, _)| *value == word) {
        if row[index].0 >= weight {
            return;
        }
        row.remove(index);
    }
    let index = row.partition_point(|entry| entry.0 >= weight);
    if index < 9 {
        row.insert(index, (weight, word, sounds));
        row.truncate(9);
    }
}

fn prediction_index(data: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut rows = PredictionRows::new();
    for (key, values) in data {
        if is_special(key) || !(4..=12).contains(&key.len()) {
            continue;
        }
        let sounds: Vec<_> = key
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|part| decode(std::str::from_utf8(part).unwrap()).unwrap())
            .collect();
        let mut tokens = values.split_ascii_whitespace();
        while let Some(word) = tokens.next() {
            let weight: f64 = tokens.next().unwrap().parse().unwrap();
            if weight < -7.2
                || word.chars().count() != sounds.len()
                || word.chars().any(|c| c.is_ascii())
            {
                continue;
            }
            let valid_readings = word.chars().enumerate().all(|(i, ch)| {
                data.get(&key[2 * i..2 * i + 2])
                    .is_some_and(|values| contains_word(values, ch.encode_utf8(&mut [0; 4])))
            });
            for (i, (split, _)) in word.char_indices().enumerate() {
                let tail = &word[split..];
                let tail_key = &key[2 * i..];
                if i > 0 && valid_readings {
                    rank_prediction(&mut rows, format!("{}:", &word[..split]), weight, word, key);
                }
                if i > 0
                    && !data
                        .get(tail_key)
                        .is_some_and(|values| contains_word(values, tail))
                {
                    continue;
                }
                let reading = &sounds[i];
                for (offset, symbol) in reading.char_indices() {
                    let prefix = &reading[..offset + symbol.len_utf8()];
                    rank_prediction(
                        &mut rows,
                        format!("{}:{prefix}", &word[..split]),
                        weight,
                        tail,
                        tail_key,
                    );
                }
            }
        }
    }
    rows.into_iter()
        .map(|(key, items)| {
            let mut value = String::new();
            for (_, word, sounds) in items {
                value.push_str(word);
                value.push(' ');
                value.push_str(sounds);
                value.push(' ');
            }
            (key, value)
        })
        .collect()
}

fn context_index(data: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut pairs = BTreeMap::new();
    for (key, values) in data {
        if is_special(key) || key.len() < 6 {
            continue;
        }
        let mut tokens = values.split_ascii_whitespace();
        while let Some(word) = tokens.next() {
            let weight: f64 = tokens.next().unwrap().parse().unwrap();
            if weight <= -7.5 || word.chars().count() * 2 != key.len() {
                continue;
            }
            for (left, right) in word.chars().zip(word.chars().skip(1)) {
                if !left.is_ascii() && !right.is_ascii() {
                    *pairs.entry((left, right)).or_insert(0u32) += 1;
                }
            }
        }
    }
    pairs
        .into_iter()
        .filter(|(_, count)| *count >= 4)
        .map(|((a, b), count)| (format!("{a}{b}"), count.min(16).to_string()))
        .collect()
}

fn parse(source: &str) -> Result<BTreeMap<String, String>, &'static str> {
    let (_, template) = source.split_once('`').ok_or("缺少詞庫模板開頭")?;
    let (template, _) = template.rsplit_once('`').ok_or("缺少詞庫模板結尾")?;
    let mut json = String::with_capacity(template.len());
    let mut chars = template.chars();
    while let Some(ch) = chars.next() {
        json.push(match ch {
            '\\' => match chars.next() {
                Some(escaped @ ('\\' | '"' | '`' | '$')) => escaped,
                _ => return Err("不支援的模板跳脫序列"),
            },
            _ => ch,
        });
    }

    let mut chars = json.chars().peekable();
    let mut rows = BTreeMap::new();
    expect_char(&mut chars, '{')?;
    loop {
        let key = read_string(&mut chars)?;
        expect_char(&mut chars, ':')?;
        let values = read_string(&mut chars)?;
        if key.is_empty() || rows.contains_key(&key) {
            return Err("空白或重複索引鍵");
        }
        if !is_special(&key) && decode(&key).is_none() {
            return Err("讀音索引鍵格式錯誤");
        }
        let mut tokens = values.split_ascii_whitespace();
        let mut pairs = Vec::new();
        while let Some(word) = tokens.next() {
            let score = tokens.next().ok_or("缺少詞頻")?;
            let value: f64 = score.parse().map_err(|_| "無效詞頻")?;
            if !value.is_finite() {
                return Err("無效詞頻");
            }
            pairs.push((word, score, value));
        }
        if pairs.is_empty() {
            return Err("空白候選詞");
        }
        pairs.sort_by(|a, b| b.2.total_cmp(&a.2));
        let sorted = pairs
            .into_iter()
            .flat_map(|(word, score, _)| [word, score])
            .collect::<Vec<_>>()
            .join(" ");
        rows.insert(key, sorted);
        match next_token(&mut chars) {
            Some(',') => {}
            Some('}') if next_token(&mut chars).is_none() => break,
            _ => return Err("詞庫物件格式錯誤"),
        }
    }
    Ok(rows)
}

fn next_token(chars: &mut impl Iterator<Item = char>) -> Option<char> {
    chars.find(|ch| !ch.is_ascii_whitespace())
}

fn expect_char(chars: &mut impl Iterator<Item = char>, expected: char) -> Result<(), &'static str> {
    (next_token(chars) == Some(expected))
        .then_some(())
        .ok_or("詞庫欄位格式錯誤")
}

fn read_string(chars: &mut impl Iterator<Item = char>) -> Result<String, &'static str> {
    expect_char(chars, '"')?;
    let mut output = String::new();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => return Ok(output),
            '\\' => match chars.next() {
                Some(escaped @ ('\\' | '"' | '/')) => output.push(escaped),
                _ => return Err("不支援的 JSON 跳脫序列"),
            },
            ch if ch <= '\u{1f}' => return Err("JSON 字串含控制字元"),
            _ => output.push(ch),
        }
    }
    Err("詞庫字串未結束")
}

fn is_special(key: &str) -> bool {
    SPECIAL_PREFIXES
        .iter()
        .any(|prefix| key.starts_with(prefix))
}

fn order(low: u8, high: u8) -> usize {
    usize::from(low - 48) + 79 * usize::from(high - 48)
}

fn decode(key: &str) -> Option<String> {
    let mut reading = String::new();
    let mut bytes = key.bytes();
    while let Some(low) = bytes.next() {
        let high = bytes.next()?;
        if !(48..=126).contains(&low) || !(48..=126).contains(&high) {
            return None;
        }
        let order = order(low, high);
        if order >= 6160 {
            return None;
        }
        for (symbols, value) in [
            ("ㄅㄆㄇㄈㄉㄊㄋㄌㄍㄎㄏㄐㄑㄒㄓㄔㄕㄖㄗㄘㄙ", order % 22),
            ("ㄧㄨㄩ", order / 22 % 4),
            ("ㄚㄛㄜㄝㄞㄟㄠㄡㄢㄣㄤㄥㄦ", order / 88 % 14),
        ] {
            if value != 0 {
                reading.push(symbols.chars().nth(value - 1)?);
            }
        }
    }
    Some(reading)
}

fn reading_index(data: &BTreeMap<String, String>) -> BTreeMap<&str, String> {
    let mut best = BTreeMap::new();
    for (key, values) in data.iter().filter(|(key, _)| !is_special(key)) {
        let reading = decode(key).expect("詞庫讀音已驗證");
        if reading.is_empty() {
            continue;
        }
        let mut tokens = values.split_ascii_whitespace();
        while let Some(word) = tokens.next() {
            let score: f64 = tokens.next().unwrap().parse().unwrap();
            if score > -8.0 && word.chars().count() <= 6 {
                let current = best.entry(word).or_insert((-8.0, String::new()));
                if score > current.0 {
                    *current = (score, reading.clone());
                }
            }
        }
    }
    let mut readings = BTreeMap::new();
    for (&word, (_, reading)) in &best {
        let character_readings: Option<String> = word
            .chars()
            .map(|ch| {
                let mut utf8 = [0; 4];
                best.get(&*ch.encode_utf8(&mut utf8))
                    .map(|(_, part)| part.as_str())
            })
            .collect();
        if word.chars().count() == 1 || character_readings.as_ref() != Some(reading) {
            readings.insert(word, reading.clone());
        }
    }
    readings
}

fn write_index<'a, K, V>(out: &Path, name: &str, rows: impl Iterator<Item = (&'a K, &'a V)>)
where
    K: AsRef<str> + 'a,
    V: AsRef<str> + 'a,
{
    let mut offsets = Vec::new();
    let mut data = Vec::new();
    for (key, value) in rows {
        offsets.extend_from_slice(&u32::try_from(data.len()).unwrap().to_le_bytes());
        data.extend_from_slice(key.as_ref().as_bytes());
        data.push(b'\t');
        data.extend_from_slice(value.as_ref().as_bytes());
    }
    offsets.extend_from_slice(&u32::try_from(data.len()).unwrap().to_le_bytes());
    fs::write(out.join(format!("{name}.offsets")), offsets).unwrap();
    if name == "words" {
        data.extend_from_slice(include_bytes!("LICENSE-McBopomofo.txt"));
    }
    fs::write(out.join(format!("{name}.data")), data).unwrap();
}
