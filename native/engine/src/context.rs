use crate::dictionary;
use std::ops::Range;

pub const PREFERENCE: f64 = 0.6;
const NEAR_TIE: f64 = 0.3;

pub type Pieces = Vec<(Range<usize>, &'static str)>;

pub enum Choice {
    Remembered,
    Natural(Pieces),
}

/// 記憶只是偏好：單字與同音字比詞頻加前後文，多字詞只在外側前後文明顯支持別的寫法時讓位。
pub fn weigh(
    keys: &[[u8; 2]],
    remembered: &str,
    left: &str,
    right: &str,
    beside_handpicked: bool,
) -> Choice {
    let (pieces, score) = natural(keys, left, right);
    let support = context(left, remembered, right) + PREFERENCE;
    let keeps = if let [(_, text)] = pieces[..] {
        let same_person = ["你妳您", "他她它牠祂"]
            .iter()
            .any(|group| group.contains(remembered) && group.contains(text));
        let ignores_frequency = keys.len() > 1 || same_person || beside_handpicked;
        let weight = |word: &str| {
            dictionary::words(keys.as_flattened())
                .find(|(text, _)| *text == word)
                .map_or(f64::NEG_INFINITY, |(_, weight)| weight)
        };
        left.is_empty() && right.is_empty()
            || ignores_frequency && support >= context(left, text, right)
            || context(left, remembered, right) + weight(remembered) + NEAR_TIE >= score
    } else {
        support >= score - natural(keys, "", "").1
    };
    if keeps {
        Choice::Remembered
    } else {
        Choice::Natural(pieces)
    }
}

fn natural(keys: &[[u8; 2]], left: &str, right: &str) -> (Pieces, f64) {
    let (spans, _) = dictionary::segment(keys);
    let top = |span: &Range<usize>| {
        dictionary::words(keys[span.clone()].as_flattened())
            .next()
            .map_or("", |(text, _)| text)
    };
    let mut pieces = Pieces::new();
    let mut total = 0.0;
    for (i, span) in spans.iter().enumerate() {
        let before = pieces.last().map_or(left, |(_, text)| *text);
        let after = spans.get(i + 1).map_or(right, top);
        if let Some((text, score)) = scored(keys[span.clone()].as_flattened(), before, after) {
            total += score;
            pieces.push((span.clone(), text));
        }
    }
    (pieces, total)
}

pub fn select(key: &[u8], left: &str, right: &str) -> Option<&'static str> {
    scored(key, left, right).map(|(text, _)| text)
}

fn scored(key: &[u8], left: &str, right: &str) -> Option<(&'static str, f64)> {
    let mut choices = dictionary::words(key).take(8);
    let (first, base) = choices.next()?;
    let mut best = first;
    let mut score = base + context(left, first, right);
    for (candidate, weight) in choices {
        if weight < base - 2.4 {
            break;
        }
        if candidate.chars().count() * 2 != key.len() {
            continue;
        }
        let value = weight + context(left, candidate, right);
        if value > score {
            score = value;
            best = candidate;
        }
    }
    Some((best, score))
}

fn context(left: &str, word: &str, right: &str) -> f64 {
    let before = left.chars().next_back();
    let after = right.chars().next();
    let affinity = dictionary::affinity(before, word.chars().next())
        + dictionary::affinity(word.chars().next_back(), after);
    affinity + cue(left, word, right)
}

pub fn cue(left: &str, word: &str, right: &str) -> f64 {
    let before = left.chars().next_back();
    let after = right.chars().next();
    let starts = |chars: &str| after.is_some_and(|c| chars.contains(c));
    let ends = |chars: &str| before.is_some_and(|c| chars.contains(c));
    let cue = match word {
        "再" => matches!(left, "明天" | "後天" | "稍後" | "待會" | "等下" | "晚點" | "下次" | "改天" | "下週" | "等會" | "以後" | "之後" | "然後" | "另外" | "請" | "麻煩")
            && starts("修試問說看來去打吃約做買傳發給寄查寫換補聊討確處安聯跟找提回幫付想決考跑開用送讀談更通繼繳加重"),
        "在" => matches!(left, "現在" | "正在" | "一直" | "還" | "已經") || starts("家校店路哪這那"),
        "稍後" => starts("再會來回通處聯提補給說"),
        "稍候" => ends("請您") && !starts("再會通處聯"),
        "氣管" => ends("進入支到塞卡吸咳") || starts("炎咳呼阻插鏡"),
        "企管" => starts("系所科班"),
        "常常" => starts("去來會有看聽想遇忘在做說出"),
        "嚐嚐" => ends("來想請你") && starts("味看這那我菜"),
        "帳戶" | "帳號" => ends("行銀人款入出轉的戶"),
        "已" => starts("收完確處提發開關到轉寄送回取通經付"),
        "以" => starts("前後上下面內外來為免及便"),
        "他" | "她" => starts("說問想回覺打講做"),
        "它" => starts("的") && ends("把將"),
        "那" => starts("邊裡個些時天") && !ends("在哪往"),
        "哪" => ends("從往到是") && starts("裡邊個天"),
        "的" => starts("人事話名書車家問東資電時朋東款"),
        "得" => ends("說做跑走吃睡寫打學過變看聽") && starts("很太真好不快慢清懂到見完"),
        "地" => ends("慢快心細輕") && starts("說走看聽做寫跑"),
        "帶" => starts("你我他她您來去走回"),
        "當心" => ends("請"),
        "需要" => starts("幫提處重等先申使"),
        "是" => starts("否真我你他這那正因不"),
        "事" => starts("情件故") || ends("沒做有"),
        "市" => starts("區場府民") || matches!(left, "台北" | "臺北" | "新北" | "台中" | "高雄"),
        "試" => ends("再想先請") && starts("看一著用"),
        "修" => starts("好改復理正") || ends("再重維"),
        "休" => starts("假息學養會"),
        _ => false,
    };
    if cue {
        2.3
    } else {
        0.0
    }
}
