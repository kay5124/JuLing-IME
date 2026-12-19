#[path = "../src/readings.rs"]
mod readings;

#[test]
fn ignores_tone_but_keeps_medial() {
    assert_eq!(readings::decode("10").unwrap(), "ㄅ");
    assert_eq!(readings::decode("F0").unwrap(), "ㄧ");
    assert_eq!(readings::decode("a?").unwrap(), "ㄆ");
    assert!(readings::decode("1").is_none());
}

#[test]
fn retains_word_exceptions_and_prefers_highest_score() {
    let index = readings::compile("10\t甲 -4 乙 -3\n20\t甲 -3\n2010\t甲乙 -3\n1020\t乙甲 -2 丙丁 -3\n1010\t乙甲 -1\n").unwrap();
    assert_eq!(index["甲"], "ㄆ");
    assert!(!index.contains_key("甲乙"));
    assert_eq!(index["乙甲"], "ㄅㄅ");
    assert_eq!(index["丙丁"], "ㄅㄆ");
}
