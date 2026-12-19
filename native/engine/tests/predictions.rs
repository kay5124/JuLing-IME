use juling_engine::Engine;
use std::collections::HashSet;

fn compose(keys: &str) -> (Engine, Vec<String>) {
    let dir = std::env::temp_dir().join(format!(
        "juling-predictions-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let mut engine = Engine::new(dir);
    for byte in keys.bytes() {
        let vk = match byte {
            b',' => 0xBC,
            b'/' => 0xBF,
            _ => u16::from(byte.to_ascii_uppercase()),
        };
        assert_eq!(engine.press(vk, false, false), None);
    }
    let suggestions = engine
        .inline_popup()
        .lines()
        .map(|line| line.strip_prefix("⇥ ").unwrap().to_owned())
        .collect();
    (engine, suggestions)
}

#[test]
fn greetings_and_service_phrases_fill_one_distinct_page() {
    for (keys, input, expected) in [
        (
            "su3cl3",
            "你好",
            &["妳好", "你好嗎", "妳好嗎", "你好啊", "你好呀", "你好請問"][..],
        ),
        ("vu,4vu,4", "謝謝", &["謝謝您", "謝謝您的耐心"][..]),
        ("vu,4vu,7", "謝謝", &["謝謝你", "謝謝您的耐心"][..]),
        ("fu/3jp4", "請問", &["請問您", "請問需要"][..]),
        ("sup6cl3", "您好", &["您好請問", "您好歡迎光臨"][..]),
        ("gl 2/3", "稍等", &["稍等一下", "稍等片刻"][..]),
    ] {
        let (engine, items) = compose(keys);
        assert_eq!(engine.view(), input);
        assert_eq!(items.len(), 9, "{input} {items:?}");
        assert_eq!(items.iter().collect::<HashSet<_>>().len(), 9);
        assert!(!items.iter().any(|item| item == input));
        for word in expected {
            assert!(items.iter().any(|item| item == word), "{word} {items:?}");
        }
    }
}

#[test]
fn shorter_endings_fill_the_page_without_losing_context() {
    let (mut engine, items) = compose("vu,4vu,4sup6");
    assert_eq!(items.len(), 9, "{items:?}");
    let mut results = HashSet::new();
    for (i, item) in items.iter().enumerate() {
        engine.press(0x09, false, false);
        engine.press(0x31 + i as u16, false, false);
        let output = engine.view();
        assert!(output.starts_with("謝謝"), "{item} -> {output}");
        assert!(results.insert(output), "{item}");
        engine = compose("vu,4vu,4sup6").0;
    }
}

#[test]
fn adopting_a_suffix_or_homophone_keeps_the_earlier_text() {
    for (keys, suggestion, result) in [
        ("fu/3gl 2/3", "請稍等一下", "請稍等一下"),
        ("vu,4vu,4sup6", "謝謝您的耐心", "謝謝您的耐心"),
        ("5j/ eji6su3cl3", "妳好嗎", "中國妳好嗎"),
    ] {
        let (mut engine, items) = compose(keys);
        let index = items
            .iter()
            .position(|word| word == suggestion)
            .unwrap_or_else(|| panic!("找不到 {suggestion} {items:?}"));
        assert_eq!(engine.press(0x09, false, false), None);
        assert_eq!(engine.press(0x31 + index as u16, false, false), None);
        assert_eq!(engine.view(), result);
        engine.clear();
    }
}
