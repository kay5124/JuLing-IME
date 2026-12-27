use juling_engine::{Engine, Preedit};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

const ENTER: u16 = 0x0D;
const TAB: u16 = 0x09;
const ESC: u16 = 0x1B;
const BACKSPACE: u16 = 0x08;
const UP: u16 = 0x26;
const DOWN: u16 = 0x28;
const LEFT: u16 = 0x25;
const RIGHT: u16 = 0x27;
const PAGE_UP: u16 = 0x21;
const PAGE_DOWN: u16 = 0x22;
const SEMICOLON: u16 = 0xBA;

struct DataDir(PathBuf);

impl DataDir {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "juling-engine-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn engine(&self) -> Engine {
        Engine::new(self.0.clone())
    }

    fn sample() -> Self {
        let dir = Self::new();
        fs::write(
            dir.0.join("phrases.txt"),
            "hi|問候|您好\nwait|稍候|請稍候，我幫您確認。\nbye|結束|再見",
        )
        .unwrap();
        dir
    }
}

impl Drop for DataDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn key(engine: &mut Engine, vk: u16) -> Option<String> {
    assert!(engine.wants(vk, false, false), "VK {vk:#X}");
    engine.press(vk, false, false)
}

fn type_keys(engine: &mut Engine, text: &str) {
    for byte in text.bytes() {
        let vk = match byte {
            b';' => SEMICOLON,
            b'/' => 0xBF,
            b',' => 0xBC,
            b'.' => 0xBE,
            b'-' => 0xBD,
            _ => u16::from(byte.to_ascii_uppercase()),
        };
        assert_eq!(key(engine, vk), None);
    }
}

fn assert_kept(engine: &mut Engine, vk: u16, shift: bool, ctrl: bool) {
    let before = engine.preedit();
    assert!(before.is_some());
    assert!(engine.wants(vk, shift, ctrl), "VK {vk:#X} 漏給應用程式");
    assert_eq!(engine.press(vk, shift, ctrl), None);
    assert_eq!(engine.preedit(), before, "VK {vk:#X}");
}

#[test]
fn no_text_key_escapes_while_a_sentence_is_unconfirmed() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    let text_keys = [0x08, 0x09, 0x0D, 0x1B, 0x2D, 0x2E, 0xE2]
        .into_iter()
        .chain(0x20..=0x28)
        .chain(0x30..=0x39)
        .chain(0x41..=0x5A)
        .chain(0x60..=0x87)
        .chain(0xBA..=0xC0)
        .chain(0xDB..=0xDF);
    for vk in text_keys {
        for opened in [None, Some(DOWN), Some(TAB), Some(b'5'.into())] {
            for (shift, ctrl) in [(false, false), (true, false), (false, true), (true, true)] {
                engine.clear();
                type_keys(&mut engine, "su3cl3");
                if let Some(open) = opened {
                    key(&mut engine, open);
                }
                assert!(
                    engine.wants(vk, shift, ctrl),
                    "VK {vk:#X} shift={shift} ctrl={ctrl} opened={opened:?}"
                );
            }
        }
    }
    for vk in [16, 17, 18, 20, 0x5B, 0x90, 0xAF] {
        assert!(!engine.wants(vk, false, true), "VK {vk:#X}");
    }
    engine.clear();
    for vk in [0x2E, 0x66, 0x6B, 0x74] {
        assert!(!engine.wants(vk, false, false), "VK {vk:#X}");
    }
}

#[test]
fn typing_over_open_choices_keeps_the_sentence_and_the_new_keys() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    type_keys(&mut engine, "su3cl3");
    key(&mut engine, DOWN);
    type_keys(&mut engine, "ji3");
    assert_preedit(&engine, "你好我", 3, 3);
    engine.clear();
    type_keys(&mut engine, "su3");
    key(&mut engine, DOWN);
    key(&mut engine, DOWN);
    let popup = engine.inline_popup();
    let highlighted = popup
        .lines()
        .find_map(|line| line.strip_prefix("▶ 2. "))
        .unwrap();
    assert_ne!(highlighted, "你");
    type_keys(&mut engine, "cl3");
    let text = engine.preedit().unwrap().text;
    assert!(text.starts_with(highlighted), "{text}");
    assert_eq!(text.chars().count(), 2);
    key(&mut engine, DOWN);
    assert_eq!(engine.press(0xBC, true, false), None);
    assert_eq!(engine.preedit().unwrap().text, format!("{text}，"));
}

#[test]
fn keypad_types_numbers_into_the_sentence() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    type_keys(&mut engine, "su3");
    for vk in [0x61, 0x6E, 0x65, 0x6B, 0x60] {
        assert_eq!(key(&mut engine, vk), None);
    }
    type_keys(&mut engine, "cl3");
    assert_eq!(key(&mut engine, ENTER).as_deref(), Some("你1.5+0好"));
}

#[test]
fn tone_digits_never_escape_an_unconfirmed_sentence() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    type_keys(&mut engine, "5j/ eji6");
    assert_preedit(&engine, "中國", 2, 2);
    let suggestions = engine.inline_popup();
    for tone in b"66347" {
        assert_eq!(key(&mut engine, (*tone).into()), None);
        assert_preedit(&engine, "中國", 2, 2);
        assert_eq!(engine.inline_popup(), suggestions);
    }
    type_keys(&mut engine, "su3cl3");
    assert_eq!(key(&mut engine, ENTER).as_deref(), Some("中國你好"));
    assert!(!engine.wants(b'6'.into(), false, false));
}

#[test]
fn tone_digits_keep_their_other_roles() {
    fn choose_sixth(engine: &mut Engine) -> String {
        let popup = engine.inline_popup();
        let sixth = popup
            .lines()
            .nth(5)
            .unwrap()
            .trim_start()
            .strip_prefix("6. ")
            .unwrap();
        key(engine, b'6'.into());
        assert_eq!(engine.preedit().unwrap().text, sixth);
        sixth.to_owned()
    }
    let dir = DataDir::new();
    let mut engine = dir.engine();
    for tone in b"6347" {
        assert!(!engine.wants((*tone).into(), false, false));
    }
    type_keys(&mut engine, "su3cl3");
    assert_kept(&mut engine, b'6'.into(), false, true);
    key(&mut engine, TAB);
    choose_sixth(&mut engine);
    engine.clear();
    type_keys(&mut engine, "su3");
    key(&mut engine, DOWN);
    let sixth = choose_sixth(&mut engine);
    key(&mut engine, 16);
    type_keys(&mut engine, "6347");
    assert_eq!(key(&mut engine, ENTER), Some(format!("{sixth}6347")));
}

#[test]
fn memory_switch_round_trips_and_clearing_preserves_preferences() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    assert!(engine.memory_enabled());
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
    engine.toggle_memory();
    assert!(!juling_engine::read_memory(&dir.0).unwrap());
    engine.clear_memory();
    assert!(!dir.engine().memory_enabled());
    juling_engine::save_memory(&dir.0, true).unwrap();
    engine.refresh_mode();
    assert!(engine.memory_enabled());
    fs::write(dir.0.join("selection-memory.txt"), "invalid").unwrap();
    assert!(juling_engine::save_memory(&dir.0, false).is_err());
    assert!(!dir.engine().memory_enabled());
    assert_eq!(
        fs::read_to_string(dir.0.join("selection-memory.txt")).unwrap(),
        "invalid"
    );
}

#[test]
fn memory_ranks_committed_choices_across_engines_only() {
    let dir = DataDir::new();
    let mut a = dir.engine();
    let mut b = dir.engine();
    type_keys(&mut a, "su3");
    key(&mut a, DOWN);
    select_popup_text(&mut a, "妳");
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
    key(&mut a, ESC);
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
    type_keys(&mut a, "su3");
    key(&mut a, DOWN);
    select_popup_text(&mut a, "妳");
    key(&mut a, BACKSPACE);
    type_keys(&mut a, "su3");
    assert_eq!(key(&mut a, ENTER).as_deref(), Some("你"));
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
    type_keys(&mut a, "su3");
    key(&mut a, DOWN);
    select_popup_text(&mut a, "妳");
    type_keys(&mut a, "cl3");
    assert_eq!(key(&mut a, ENTER).as_deref(), Some("妳好"));
    b.refresh_mode();
    type_keys(&mut b, "su3");
    assert_eq!(b.view(), "妳");
    b.toggle_auto_select();
    assert_eq!(b.view(), "你");
    key(&mut b, DOWN);
    assert!(b.inline_popup().starts_with("▶ 1. 你\n  2. 妳"));
    b.clear();
    b.toggle_auto_select();
    b.toggle_memory();
    type_keys(&mut b, "su3");
    assert_eq!(b.view(), "你");
    b.toggle_memory();
    assert_eq!(b.view(), "妳");
    b.clear_memory();
    assert_eq!(b.view(), "你");
    assert!(b.memory_enabled());
}

#[test]
fn memory_skips_every_sentence_touched_while_private() {
    let dir = DataDir::new();
    let mut a = dir.engine();
    a.set_private(true);
    type_keys(&mut a, "su3");
    key(&mut a, DOWN);
    select_popup_text(&mut a, "妳");
    a.set_private(false);
    type_keys(&mut a, "cl3");
    assert_eq!(key(&mut a, ENTER).as_deref(), Some("妳好"));
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
    a.set_private(false);
    type_keys(&mut a, "su3");
    key(&mut a, DOWN);
    select_popup_text(&mut a, "妳");
    assert_eq!(key(&mut a, ENTER).as_deref(), Some("妳"));
    assert!(fs::read_to_string(dir.0.join("selection-memory.txt"))
        .unwrap()
        .contains('妳'));
}

#[test]
fn memory_clear_and_disable_protect_against_old_windows() {
    for disable in [true, false] {
        let dir = DataDir::new();
        let mut a = dir.engine();
        type_keys(&mut a, "su3cl3");
        key(&mut a, TAB);
        select_popup_text(&mut a, "妳好");
        if disable {
            juling_engine::save_memory(&dir.0, false).unwrap();
            juling_engine::save_memory(&dir.0, true).unwrap();
        } else {
            juling_engine::clear_memory(&dir.0).unwrap();
        }
        a.refresh_mode();
        assert_eq!(key(&mut a, ENTER).as_deref(), Some("妳好"));
        let mut b = dir.engine();
        type_keys(&mut b, "su3cl3");
        assert_eq!(b.view(), "你好");
    }
}

#[test]
fn memory_learns_only_final_handpicked_dictionary_words() {
    let dir = DataDir::new();
    let mut a = dir.engine();
    type_keys(&mut a, "su3cl3");
    key(&mut a, TAB);
    select_popup_text(&mut a, "妳好");
    key(&mut a, 16);
    type_keys(&mut a, "test");
    assert_eq!(key(&mut a, ENTER).as_deref(), Some("妳好test"));
    let raw = fs::read_to_string(dir.0.join("selection-memory.txt")).unwrap();
    assert_eq!(raw.lines().count(), 2);
    assert!(raw.ends_with("\t妳好\n"));
    let mut b = dir.engine();
    type_keys(&mut b, "su3cl3");
    assert_eq!(b.view(), "妳好");
    assert_eq!(suggestions(&b)[0], "妳好");
    key(&mut b, DOWN);
    assert!(b.inline_popup().starts_with("▶ 1. 妳好"));
    select_popup_text(&mut b, "你好");
    assert_eq!(key(&mut b, ENTER).as_deref(), Some("你好"));
    a.refresh_mode();
    type_keys(&mut a, "su3cl3");
    assert_eq!(a.view(), "你好");
    assert_eq!(suggestions(&a)[0], "你好");
}

#[test]
fn memory_prefers_a_chosen_word_over_the_original_split() {
    let dir = DataDir::new();
    let mut a = dir.engine();
    type_keys(&mut a, "18 1j4");
    key(&mut a, DOWN);
    select_popup_text(&mut a, "八部");
    assert_eq!(key(&mut a, ENTER).as_deref(), Some("八部"));
    let mut b = dir.engine();
    type_keys(&mut b, "18 1j4");
    assert_eq!(b.view(), "八部");
    b.toggle_auto_select();
    assert_ne!(b.view(), "八部");
    key(&mut b, DOWN);
    assert!(b.inline_popup().starts_with("▶ 1. 不\n  2. 八部"));
}

#[test]
fn memory_learns_custom_compound_words_over_dictionary_entries() {
    // 情境 1：手動依序選「句」與「翎」組成非詞典詞「句翎」，下次輸入直接優先出現「句翎」而非字典詞「巨靈」。
    let dir = DataDir::new();
    let mut a = dir.engine();
    type_keys(&mut a, "rm4");
    key(&mut a, DOWN);
    select_popup_text(&mut a, "句");
    type_keys(&mut a, "xu/6");
    key(&mut a, DOWN);
    select_popup_text(&mut a, "翎");
    assert_eq!(key(&mut a, ENTER).as_deref(), Some("句翎"));

    let mut b = dir.engine();
    type_keys(&mut b, "rm4xu/6");
    assert_eq!(b.view(), "句翎");
    b.toggle_auto_select();
    key(&mut b, DOWN);
    assert!(b.inline_popup().starts_with("▶ 1. 巨靈\n  2. 句翎"));

    // 情境 2：已有單字記憶「句」「翎」，拆開字典詞「巨靈」時只改第一字也應記成「句翎」。
    let dir2 = DataDir::new();
    let mut c = dir2.engine();
    type_keys(&mut c, "rm4");
    key(&mut c, DOWN);
    select_popup_text(&mut c, "句");
    assert_eq!(key(&mut c, ENTER).as_deref(), Some("句"));
    type_keys(&mut c, "xu/6");
    key(&mut c, DOWN);
    select_popup_text(&mut c, "翎");
    assert_eq!(key(&mut c, ENTER).as_deref(), Some("翎"));

    let mut d = dir2.engine();
    type_keys(&mut d, "rm4");
    key(&mut d, DOWN);
    select_popup_text(&mut d, "句");
    type_keys(&mut d, "xu/6");
    assert_eq!(d.view(), "句翎");
    assert_eq!(key(&mut d, ENTER).as_deref(), Some("句翎"));

    let mut e = dir2.engine();
    type_keys(&mut e, "rm4xu/6");
    assert_eq!(e.view(), "句翎");
}

#[test]
fn memory_does_not_learn_a_word_interrupted_by_invalid_input() {
    let dir = DataDir::new();
    let mut a = dir.engine();
    type_keys(&mut a, "su3cl3");
    key(&mut a, TAB);
    select_popup_text(&mut a, "妳好");
    key(&mut a, LEFT);
    type_keys(&mut a, "su");
    let committed = key(&mut a, ENTER).unwrap();
    assert_ne!(committed, "妳好");
    assert!(!dir.0.join("selection-memory.txt").exists());
}

#[test]
fn memory_accepts_fresh_selections_after_clear_and_ranked_service_phrases() {
    let dir = DataDir::new();
    let mut a = dir.engine();
    juling_engine::clear_memory(&dir.0).unwrap();
    type_keys(&mut a, "su3cl3");
    key(&mut a, TAB);
    select_popup_text(&mut a, "你好請問");
    assert_eq!(key(&mut a, ENTER).as_deref(), Some("你好請問"));
    let mut b = dir.engine();
    type_keys(&mut b, "su3cl3");
    assert_eq!(suggestions(&b)[0], "你好請問");
}

#[test]
fn memory_clear_removes_only_interrupted_selection_writes() {
    let dir = DataDir::new();
    let interrupted = dir.0.join(".selection-memory.txt.123.45.tmp");
    let other = dir.0.join(".selection-memory.txt.my.notes.tmp");
    fs::write(&interrupted, "舊記憶").unwrap();
    fs::write(&other, "其他檔案").unwrap();
    juling_engine::clear_memory(&dir.0).unwrap();
    assert!(!interrupted.exists());
    assert_eq!(fs::read_to_string(other).unwrap(), "其他檔案");
}

#[test]
fn memory_writer_drains_on_close_and_merges_different_windows() {
    let dir = DataDir::new();
    let mut a = dir.engine();
    let mut b = dir.engine();
    a.start_memory_writer();
    b.start_memory_writer();
    for (instance, keys, choice) in [(&mut a, "su3", "妳"), (&mut b, "cl3", "郝")] {
        type_keys(instance, keys);
        key(instance, DOWN);
        select_popup_text(instance, choice);
        assert_eq!(key(instance, ENTER).as_deref(), Some(choice));
    }
    drop(a);
    drop(b);
    let mut c = dir.engine();
    for (keys, choice) in [("su3", "妳"), ("cl3", "郝")] {
        type_keys(&mut c, keys);
        assert_eq!(c.view(), choice);
        c.clear();
    }
}

#[test]
fn memory_fails_closed_and_does_not_block_commits() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    let lock = fs::File::create(dir.0.join(".selection-memory.lock")).unwrap();
    lock.try_lock().unwrap();
    type_keys(&mut engine, "su3");
    key(&mut engine, DOWN);
    select_popup_text(&mut engine, "妳");
    assert_eq!(key(&mut engine, ENTER).as_deref(), Some("妳"));
    assert!(!dir.0.join("selection-memory.txt").exists());
    drop(lock);
    fs::write(dir.0.join("selection-memory.txt"), "on\t1\n\\O\t壞\n").unwrap();
    engine.refresh_mode();
    type_keys(&mut engine, "su3");
    assert_eq!(engine.view(), "你");
    fs::write(dir.0.join("selection-memory.txt"), "bad").unwrap();
    juling_engine::clear_memory(&dir.0).unwrap();
    assert!(!juling_engine::read_memory(&dir.0).unwrap());
}

#[test]
fn phrases_cover_the_caret_and_keep_singles_on_page_one() {
    for horizontal in [false, true] {
        let dir = DataDir::new();
        let mut engine = dir.engine();
        if horizontal {
            engine.toggle_horizontal();
        }
        type_keys(&mut engine, "wu0 fu4");
        key(&mut engine, DOWN);
        assert!(engine.inline_popup().starts_with("▶ 1. 天氣\n"));
        assert_preedit(&engine, "天氣", 0, 2);
        let popup = engine.inline_popup();
        let singles = popup.lines().position(|s| s.ends_with(". 氣")).unwrap();
        assert!((1..=4).contains(&singles));
        for _ in 0..singles {
            key(&mut engine, if horizontal { RIGHT } else { DOWN });
        }
        assert_preedit(&engine, "天氣", 1, 2);
        let expand = if horizontal { DOWN } else { RIGHT };
        key(&mut engine, expand);
        assert!(engine.inline_popup().starts_with("\x1eGRID\n"));
        key(&mut engine, PAGE_DOWN);
        assert_preedit(&engine, "天氣", 1, 2);
        key(&mut engine, PAGE_UP);
        assert_preedit(&engine, "天氣", 0, 2);
        key(&mut engine, ENTER);
        assert_eq!(key(&mut engine, ENTER).unwrap(), "天氣");
        type_keys(&mut engine, "su3cl3");
        key(&mut engine, LEFT);
        key(&mut engine, DOWN);
        assert_preedit(&engine, "你好", 0, 2);
        assert!(engine.inline_popup().starts_with("▶ 1. 你好\n  2. 妳好\n"));
        key(&mut engine, b'2'.into());
        assert_preedit(&engine, "妳好", 2, 2);
        type_keys(&mut engine, "ji3");
        assert_eq!(engine.view(), "妳好我");
    }
}

#[test]
fn phrases_in_the_middle_stop_at_literals() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    type_keys(&mut engine, "su3cl3a8 ");
    key(&mut engine, LEFT);
    key(&mut engine, LEFT);
    key(&mut engine, DOWN);
    assert_preedit(&engine, "你好嗎", 0, 3);
    assert!(engine
        .inline_popup()
        .starts_with("▶ 1. 你好嗎\n  2. 妳好嗎"));
    select_popup_text(&mut engine, "妳好");
    assert_preedit(&engine, "妳好嗎", 2, 2);
    engine.clear();
    type_keys(&mut engine, "5j/ eji6bp6");
    key(&mut engine, LEFT);
    key(&mut engine, DOWN);
    assert!(engine
        .inline_popup()
        .lines()
        .take(4)
        .any(|s| s.ends_with(". 中國人")));
    engine.clear();
    for (vk, literal) in [(0xBC, "，"), (65, "A")] {
        type_keys(&mut engine, "su3");
        engine.press(vk, true, false);
        type_keys(&mut engine, "cl3");
        assert_eq!(engine.view(), format!("你{literal}好"));
        key(&mut engine, DOWN);
        assert!(!engine.inline_popup().contains("你好"));
        engine.clear();
    }
}

#[test]
fn distant_context_survives_multiple_commits_but_not_clear() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    type_keys(&mut engine, "u g/ gji ul4ru,4");
    assert_eq!(engine.view(), "醫生說要戒");
    engine.clear();
    for segment in ["u g/ ", "gji ul4"] {
        type_keys(&mut engine, segment);
        key(&mut engine, ENTER);
    }
    type_keys(&mut engine, "ru,4");
    assert_eq!(engine.view(), "戒");
    engine.clear();
    type_keys(&mut engine, "gji ul4ru,4");
    assert_ne!(engine.view(), "說要戒");
    type_keys(&mut engine, "u0 ");
    assert_eq!(engine.view(), "說要戒菸");
    assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
}

#[test]
fn a_lone_syllable_without_context_keeps_the_dictionary_default() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    for keys in ["5j ", "g4", "u4", "y94", "ru4", "5p ", "vu,3", "xu3"] {
        engine.clear();
        type_keys(&mut engine, keys);
        let automatic = engine.view();
        engine.toggle_auto_select();
        assert_eq!(automatic, engine.view(), "{keys}");
        engine.toggle_auto_select();
    }
    engine.clear();
    type_keys(&mut engine, "5j ");
    assert_eq!(engine.view(), "朱");
}

#[test]
fn everyday_phrases_resist_sparse_context_and_keep_default_pronouns() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    for (keys, text) in [
        ("5k4ek7ej/ s/6gk6ai7g6c.4cjo4cl3", "這個功能什麼時候會好"),
        ("su3s831u0 d042k62l4cj84au04a8 ", "你那邊看得到畫面嗎"),
        ("g.3ru 1032k7cj84au04ql32ul4xul3", "手機版的畫面跑掉了"),
        (
            "5k4ek7vu;41j4xu3au04u.3cp32ji 5l4qu04",
            "這個相簿裡面有很多照片",
        ),
        ("y xul4dj4xu06vu04m6g6", "資料庫連線逾時"),
        ("ji3vu;3fm4n z831j4", "我想去司法部"),
        ("5k4u;4cjo4z;6c94ej/ ej/4jo4g/ ", "這樣會妨害公共衛生"),
        ("g4fu/61u/41j6ru0320 ", "事情並不簡單"),
        ("w8 ru/3el4w8 1j6ul4x96", "他警告他不要來"),
        ("284cji3u4fu3fm4t z04", "大夥一起去吃飯"),
        ("ji3ap7yji4xk72jo42k7g4fu/6", "我們做了對的事情"),
        ("w8 gji w8 au/6wu0 1j6cjo4x96", "他說他明天不會來"),
    ] {
        engine.clear();
        type_keys(&mut engine, keys);
        assert_eq!(engine.view(), text);
        assert_eq!(key(&mut engine, ENTER).as_deref(), Some(text));
    }
}

#[test]
fn confirming_the_first_choice_does_not_rewrite_neighbors() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    for keys in [
        "au/6wu0 y94vu. ",
        "y xul4dj4xu06vu04m6g6",
        "u g/ gji ul4ru,4",
        "g.3ru 1032k7cj84au04ql32ul4xul3",
        "5k4ek7vu;41j4xu3au04u.3cp32ji 5l4qu04",
        "ji3ap7yji4xk72jo42k7g4fu/6",
    ] {
        for left in 0..keys.chars().filter(|c| " 6347".contains(*c)).count() {
            engine.clear();
            type_keys(&mut engine, keys);
            let before = engine.view();
            for _ in 0..left {
                key(&mut engine, LEFT);
            }
            key(&mut engine, DOWN);
            key(&mut engine, ENTER);
            assert_eq!(engine.view(), before, "向左移動 {left} 次");
        }
    }
}

#[test]
fn first_highlight_is_the_displayed_segment_and_confirmation_locks_it() {
    for confirm in [Some(ENTER), Some(b'1'.into()), Some(ESC), None] {
        let dir = DataDir::new();
        let mut engine = dir.engine();
        type_keys(&mut engine, "au/6wu0 y94");
        key(&mut engine, DOWN);
        assert_preedit(&engine, "明天在", 2, 3);
        assert!(engine.inline_popup().starts_with("▶ 1. 在\n"));
        assert!(!engine.inline_popup().contains("添在"));
        if let Some(vk) = confirm {
            key(&mut engine, vk);
        }
        type_keys(&mut engine, "vu. ");
        if confirm.is_some_and(|vk| vk != ESC) {
            assert_eq!(engine.view(), "明天在修");
            key(&mut engine, ENTER);
            assert!(dir.0.join("selection-memory.txt").exists());
        } else {
            assert_eq!(engine.view(), "明天再修");
            key(&mut engine, ENTER);
            assert!(!dir.0.join("selection-memory.txt").exists());
        }
    }
}

#[test]
fn later_input_revises_only_unconfirmed_homophones() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    type_keys(&mut engine, "au/6wu0 y94");
    assert_eq!(engine.view(), "明天在");
    type_keys(&mut engine, "vu. ");
    assert_eq!(engine.view(), "明天再修");
    key(&mut engine, LEFT);
    key(&mut engine, DOWN);
    select_popup_text(&mut engine, "在");
    key(&mut engine, RIGHT);
    type_keys(&mut engine, "cl3");
    assert!(engine.view().starts_with("明天在"));
    engine.clear();
    type_keys(&mut engine, "su3cl3");
    key(&mut engine, DOWN);
    select_popup_text(&mut engine, "妳好");
    key(&mut engine, LEFT);
    type_keys(&mut engine, "ji3");
    assert_eq!(engine.view(), "妳我好");
    key(&mut engine, BACKSPACE);
    assert_eq!(engine.view(), "妳好");
}

#[test]
fn committed_context_is_temporary_and_never_crosses_private_input() {
    let dir = DataDir::new();
    for reset in ["continue", "clear", "private", "private_commit"] {
        let mut engine = dir.engine();
        engine.set_private(reset == "private_commit");
        type_keys(&mut engine, "au/6wu0 ");
        assert_eq!(key(&mut engine, ENTER).unwrap(), "明天");
        if reset == "clear" {
            engine.clear();
        }
        engine.set_private(reset == "private");
        engine.set_private(false);
        type_keys(&mut engine, "y94vu. ");
        assert_eq!(
            engine.view(),
            if reset == "continue" {
                "再修"
            } else {
                "在修"
            },
            "{reset}"
        );
        key(&mut engine, ENTER);
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 0);
    }
}

/// 背景瀏覽器停在密碼欄會讓全系統突然變成私密狀態，打到一半的句子不能跟著變。
#[test]
fn turning_private_mid_sentence_changes_nothing_on_screen() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    type_keys(&mut engine, "au/6wu0 ");
    key(&mut engine, ENTER);
    type_keys(&mut engine, "y94vu. ");
    engine.set_private(true);
    assert_eq!(engine.view(), "再修");
    assert_eq!(key(&mut engine, ENTER).as_deref(), Some("再修"));
    engine.set_private(false);
    type_keys(&mut engine, "y94vu. ");
    assert_eq!(engine.view(), "在修", "私密句子結束後前文要清掉");

    engine.clear();
    type_keys(&mut engine, "au/6wu0 ");
    key(&mut engine, ENTER);
    type_keys(&mut engine, "5j/ ");
    key(&mut engine, TAB);
    let list = engine.inline_popup();
    let first = list.lines().find_map(|line| line.strip_prefix("▶ 1. "));
    let first = first.unwrap().to_owned();
    engine.set_private(true);
    assert_eq!(engine.inline_popup(), list, "預測清單不能消失");
    assert_eq!(key(&mut engine, b'1'.into()), None);
    assert_eq!(engine.preedit().unwrap().text, first);
    key(&mut engine, ENTER);
    assert!(!dir.0.join("selection-memory.txt").exists());
}

#[test]
fn contextual_homophones_stay_in_the_preview_and_commit() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    for (keys, expected) in [
        ("au/6wu0 y94vu. ", "明天再修"),
        ("vu04y94y94ru8 ", "現在在家"),
        ("su3y94ru8 ", "你在家"),
    ] {
        type_keys(&mut engine, keys);
        assert_eq!(engine.view(), expected);
        assert_eq!(key(&mut engine, ENTER).as_deref(), Some(expected));
    }
}

fn remember(dir: &DataDir, keys: &str, choice: &str) {
    let mut engine = dir.engine();
    type_keys(&mut engine, keys);
    key(&mut engine, DOWN);
    select_popup_text(&mut engine, choice);
    assert!(key(&mut engine, ENTER).unwrap().ends_with(choice));
}

#[test]
fn remembered_words_yield_to_the_surrounding_sentence() {
    for (keys, choice, sentence, expected) in [
        ("y94", "在", "au/6wu0 y94vu. ", "明天再修"),
        ("y94", "再", "vu04y94y94ru8 ", "現在在家"),
        ("nji3", "鎖", "ji3nji3", "我所"),
        ("g4", "事", "ji3g4", "我是"),
        ("vu;3", "享", "ji3vu;3", "我想"),
        ("294", "待", "ji3294su3", "我帶你"),
        ("au/6wu0 y94", "在", "au/6wu0 y94vu. ", "明天再修"),
    ] {
        let dir = DataDir::new();
        remember(&dir, keys, choice);
        let mut engine = dir.engine();
        type_keys(&mut engine, sentence);
        assert_eq!(engine.view(), expected, "記住「{choice}」");
        key(&mut engine, DOWN);
        let popup = engine.inline_popup();
        let first = popup.lines().next().unwrap().strip_prefix("▶ 1. ").unwrap();
        assert!(
            expected.ends_with(first),
            "記住「{choice}」：{}",
            engine.inline_popup()
        );
    }
}

#[test]
fn preference_still_decides_when_the_sentence_gives_no_evidence() {
    let dir = DataDir::new();
    remember(&dir, "su3", "妳");
    let mut engine = dir.engine();
    type_keys(&mut engine, "su3ql3");
    assert_eq!(engine.view(), "妳跑");
}

#[test]
fn a_correction_inside_a_sentence_only_sticks_to_that_sentence() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    type_keys(&mut engine, "au/6wu0 y94");
    key(&mut engine, DOWN);
    select_popup_text(&mut engine, "在");
    type_keys(&mut engine, "vu. ");
    assert_eq!(key(&mut engine, ENTER).as_deref(), Some("明天在修"));
    let mut engine = dir.engine();
    for (keys, expected) in [
        ("au/6wu0 y94vu. ", "明天在修"),
        ("au/6wu0 y94gji ", "明天再說"),
    ] {
        type_keys(&mut engine, keys);
        assert_eq!(engine.view(), expected);
        key(&mut engine, ENTER);
    }
}

#[test]
fn manual_choice_wins_and_auto_selection_is_remembered() {
    let dir = DataDir::new();
    let mut first = dir.engine();
    let mut second = dir.engine();
    assert!(first.auto_select());
    type_keys(&mut first, "au/6wu0 y94");
    key(&mut first, DOWN);
    select_popup_text(&mut first, "在");
    type_keys(&mut first, "vu. ");
    assert_eq!(key(&mut first, ENTER).as_deref(), Some("明天在修"));
    type_keys(&mut first, "au/6wu0 y94vu. ");
    assert_eq!(first.view(), "明天在修");
    first.clear_memory();
    assert_eq!(first.view(), "明天再修");
    first.toggle_auto_select();
    assert_eq!(first.view(), "明天在修");
    first.clear();
    assert!(!first.auto_select());
    assert!(!dir.engine().auto_select());
    second.refresh_mode();
    assert!(!second.auto_select());
    second.toggle_auto_select();
    first.refresh_mode();
    assert!(first.auto_select());
    assert!(dir.engine().auto_select());
    assert_eq!(
        fs::read_to_string(dir.0.join("autoselect.txt")).unwrap(),
        "on"
    );
    assert!(dir.0.join("selection-memory.txt").exists());
    assert!(!dir.0.join("phrases.txt").exists());
}

#[test]
fn auto_select_does_not_modify_phrases_or_lose_unsaved_settings() {
    let dir = DataDir::new();
    fs::write(dir.0.join("phrases.txt"), "test|測試|明天在修 A00001 2,345").unwrap();
    let mut engine = dir.engine();
    type_keys(&mut engine, ";;test");
    assert_eq!(
        key(&mut engine, ENTER).as_deref(),
        Some("明天在修 A00001 2,345")
    );
    fs::create_dir(dir.0.join("autoselect.txt")).unwrap();
    engine.toggle_auto_select();
    assert!(engine.auto_select());
    assert!(engine.view().contains("無法儲存自動選字設定"));
}

#[test]
fn switching_between_two_open_programs_refreshes_the_saved_mode() {
    let dir = DataDir::new();
    let mut chat = dir.engine();
    let mut editor = dir.engine();
    chat.toggle();
    editor.refresh_mode();
    assert!(editor.simplified());
    editor.toggle();
    chat.refresh_mode();
    assert!(!chat.simplified());
}

#[test]
fn types_standard_bopomofo_and_selects_dictionary_phrases() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    assert!(!engine.simplified());
    assert!(!engine.wants(ENTER, false, false));
    type_keys(&mut engine, "5j");
    assert_eq!(engine.view(), "ㄓㄨ");
    type_keys(&mut engine, "4up ");
    assert_eq!(engine.view(), "注音");
    assert_eq!(key(&mut engine, ENTER).as_deref(), Some("注音"));
    type_keys(&mut engine, "ji3");
    assert_eq!(key(&mut engine, ENTER).as_deref(), Some("我"));
    type_keys(&mut engine, "5j/ eji6");
    assert_eq!(key(&mut engine, ENTER).as_deref(), Some("中國"));
    type_keys(&mut engine, "fu4fu.6");
    assert_eq!(key(&mut engine, ENTER).as_deref(), Some("氣球"));
}

#[test]
fn grid_expands_without_moving_and_numbers_follow_the_highlighted_column() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    type_keys(&mut engine, "u4");
    key(&mut engine, DOWN);
    key(&mut engine, DOWN);
    let page = engine.inline_popup();
    let original = engine.preedit();
    key(&mut engine, RIGHT);
    let grid = engine.inline_popup();
    assert!(grid.starts_with("\x1eGRID\n"));
    assert_eq!(grid.lines().count(), 28);
    assert!(grid.contains(&page));
    assert_eq!(engine.preedit(), original);
    assert_eq!(engine.popup_text(false), engine.view());
    key(&mut engine, LEFT);
    assert_eq!(engine.inline_popup(), page);
    key(&mut engine, TAB);
    assert_eq!(engine.inline_popup(), grid);
    key(&mut engine, RIGHT);
    let second = engine.inline_popup();
    assert!(second.lines().nth(11).unwrap().starts_with("▶ 2. "));
    let sixth = second
        .lines()
        .nth(15)
        .unwrap()
        .strip_prefix("  6. ")
        .unwrap();
    key(&mut engine, b'6'.into());
    assert_eq!(engine.preedit().unwrap().text, sixth);
    assert_eq!(key(&mut engine, ENTER).unwrap(), sixth);
    let mut next = dir.engine();
    type_keys(&mut next, "u4");
    key(&mut next, DOWN);
    assert_eq!(next.inline_popup().lines().count(), 9);
    assert_eq!(
        next.inline_popup().lines().next().unwrap(),
        format!("▶ 1. {sixth}")
    );
}

#[test]
fn grid_pages_and_mid_sentence_selection_preserve_neighbors() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    type_keys(&mut engine, "su3u4ji3");
    key(&mut engine, LEFT);
    key(&mut engine, DOWN);
    let before = engine.preedit().unwrap();
    key(&mut engine, RIGHT);
    let first = engine.inline_popup();
    assert!(first.starts_with("\x1eGRID\n"));
    key(&mut engine, PAGE_DOWN);
    let later = engine.inline_popup();
    assert_ne!(later, first);
    key(&mut engine, PAGE_UP);
    assert_eq!(engine.inline_popup(), first);
    key(&mut engine, RIGHT);
    key(&mut engine, RIGHT);
    let third = engine.inline_popup();
    let selected = third
        .lines()
        .nth(19)
        .unwrap()
        .strip_prefix("▶ 1. ")
        .unwrap();
    key(&mut engine, ENTER);
    let mut expected = before.text;
    let start = expected.char_indices().nth(1).unwrap().0;
    let end = expected.char_indices().nth(2).unwrap().0;
    expected.replace_range(start..end, selected);
    assert_eq!(engine.preedit().unwrap().text, expected);
    key(&mut engine, DOWN);
    key(&mut engine, RIGHT);
    key(&mut engine, ESC);
    assert_eq!(engine.preedit().unwrap().text, expected);
    assert_eq!(key(&mut engine, ENTER), Some(expected));
}

#[test]
fn grid_returns_to_the_same_choice_in_the_third_row_or_column() {
    for (horizontal, forward, back, step) in [(false, RIGHT, LEFT, DOWN), (true, DOWN, UP, RIGHT)] {
        let dir = DataDir::new();
        juling_engine::save_horizontal(&dir.0, horizontal).unwrap();
        let mut engine = dir.engine();
        type_keys(&mut engine, "u4");
        key(&mut engine, DOWN);
        key(&mut engine, forward);
        assert!(engine.inline_popup().starts_with("\x1eGRID\n"));
        key(&mut engine, step);
        key(&mut engine, forward);
        key(&mut engine, forward);
        let third = engine.inline_popup();
        assert!(third.lines().nth(20).unwrap().starts_with("▶ 2. "));
        key(&mut engine, forward);
        let next = engine.inline_popup();
        assert!(next.starts_with("\x1eGRID\n"));
        assert_ne!(next, third);
        key(&mut engine, back);
        assert_eq!(engine.inline_popup(), third);
        key(&mut engine, b'2'.into());
        assert_eq!(engine.preedit().unwrap().text, "裔");
    }
}

#[test]
fn grid_preserves_horizontal_preference_and_composition_navigation() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    engine.toggle_horizontal();
    type_keys(&mut engine, "su3u4");
    key(&mut engine, LEFT);
    key(&mut engine, RIGHT);
    assert_eq!(engine.preedit().unwrap().start, 2);
    key(&mut engine, DOWN);
    key(&mut engine, RIGHT);
    let single = engine.inline_popup();
    assert_eq!(single.lines().count(), 9);
    assert!(single.lines().nth(1).unwrap().starts_with("▶ 2. "));
    key(&mut engine, DOWN);
    let grid = engine.inline_popup();
    assert!(grid.starts_with("\x1eGRID\n"));
    engine.refresh_mode();
    assert_eq!(engine.inline_popup(), grid);
    key(&mut engine, LEFT);
    assert!(engine.inline_popup().starts_with("\x1eGRID\n▶ 1. "));
    key(&mut engine, RIGHT);
    key(&mut engine, UP);
    assert_eq!(engine.inline_popup(), single);
    assert!(engine.horizontal());
    assert_eq!(engine.press(TAB, true, false), None);
    assert_eq!(engine.inline_popup(), grid);
}

#[test]
fn selects_and_retains_candidates_through_further_typing() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    type_keys(&mut engine, "5j/ eji6");
    key(&mut engine, DOWN);
    assert!(engine
        .view()
        .lines()
        .skip(1)
        .any(|line| line.contains('國')));
    key(&mut engine, ESC);
    assert_eq!(engine.view(), "中國");
    key(&mut engine, ESC);
    assert!(engine.view().is_empty());

    type_keys(&mut engine, "su3");
    key(&mut engine, DOWN);
    let first = engine.view();
    key(&mut engine, RIGHT);
    assert_ne!(engine.view(), first);
    key(&mut engine, LEFT);
    assert_eq!(engine.view(), first);
    key(&mut engine, b'2'.into());
    let chosen = engine.view();
    assert_ne!(chosen, "你");
    type_keys(&mut engine, "ji3");
    assert_eq!(engine.view(), format!("{chosen}我"));
    assert_eq!(key(&mut engine, ENTER), Some(format!("{chosen}我")));
}

#[test]
fn backspace_cancel_and_punctuation_preserve_text() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    type_keys(&mut engine, "5j4");
    let first = engine.view();
    type_keys(&mut engine, "up");
    key(&mut engine, BACKSPACE);
    assert_eq!(engine.view(), format!("{first}ㄧ"));
    key(&mut engine, BACKSPACE);
    assert_eq!(engine.view(), first);
    key(&mut engine, BACKSPACE);
    assert!(engine.view().is_empty());
    type_keys(&mut engine, "5j4up ");
    assert!(engine.wants(0xBC, true, false));
    assert_eq!(engine.press(0xBC, true, false), None);
    assert_preedit(&engine, "注音，", 3, 3);
    assert!(engine.wants(0xBE, false, true));
    assert_eq!(engine.press(0xBE, false, true), None);
    assert_preedit(&engine, "注音，。", 4, 4);
    assert_eq!(key(&mut engine, ENTER).as_deref(), Some("注音，。"));
    // 沒有組字時，標點直接送出，不留底線。
    assert_eq!(engine.press(0xBE, false, true).as_deref(), Some("。"));
    assert_eq!(engine.preedit(), None);
    type_keys(&mut engine, "ji3");
    engine.clear();
    assert!(engine.view().is_empty());
}

#[cfg(windows)]
#[test]
fn simplified_converts_only_committed_text_and_is_persisted() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    type_keys(&mut engine, "5j/ eji6");
    assert!(engine.wants(b'G'.into(), true, true));
    assert_eq!(engine.press(b'G'.into(), true, true), None);
    assert!(engine.simplified());
    assert_eq!(engine.view(), "中國");
    assert_preedit(&engine, "中國", 2, 2);
    key(&mut engine, DOWN);
    let page = engine.view();
    assert!(!page.contains('国'));
    assert!(!engine.inline_popup().contains('国'));
    let choice = page
        .lines()
        .skip(1)
        .position(|line| line.ends_with('國'))
        .expect("國 or 中國 in the first page");
    engine.toggle();
    assert_eq!(engine.view(), page);
    engine.toggle();
    assert_eq!(key(&mut engine, b'1' as u16 + choice as u16), None);
    assert_eq!(engine.view(), "中國");
    assert_eq!(key(&mut engine, ENTER).as_deref(), Some("中国"));
    assert_eq!(
        fs::read_to_string(dir.0.join("mode.txt")).unwrap(),
        "simplified"
    );
    let mut reopened = dir.engine();
    assert!(reopened.simplified());
    type_keys(&mut reopened, "5j/ eji6");
    assert_eq!(reopened.view(), "中國");
    assert_eq!(reopened.press(0xBC, true, false), None);
    assert_eq!(reopened.view(), "中國，");
    assert_eq!(key(&mut reopened, ENTER).as_deref(), Some("中国，"));
    reopened.toggle();
    assert!(!dir.engine().simplified());
}

#[test]
fn punctuation_width_round_trip_without_committing_or_touching_phrases() {
    let dir = DataDir::sample();
    let mut engine = dir.engine();
    let mut other = dir.engine();
    assert_eq!(engine.width_label(), "全形");
    for (vk, expected) in [(0xbc, "，"), (0xbe, "。"), (0x31, "！"), (0xbf, "？")] {
        assert_eq!(engine.press(vk, true, false).as_deref(), Some(expected));
        assert_eq!(engine.preedit(), None);
    }
    type_keys(&mut engine, "5j/ eji6");
    assert!(engine.wants(32, true, false));
    assert_eq!(engine.press(32, true, false), None);
    assert_eq!(engine.view(), "中國");
    assert_eq!(engine.width_label(), "半形");
    assert!(!dir.engine().full_width());
    other.refresh_mode();
    assert!(!other.full_width());
    assert_eq!(engine.press(0xbc, true, false), None);
    assert_preedit(&engine, "中國,", 3, 3);
    assert_eq!(key(&mut engine, ENTER).as_deref(), Some("中國,"));
    for (vk, expected) in [(0xbe, "."), (0x31, "!"), (0xbf, "?")] {
        assert_eq!(engine.press(vk, true, false).as_deref(), Some(expected));
        assert_eq!(engine.preedit(), None);
    }
    type_keys(&mut engine, ";;wait");
    engine.press(32, true, false);
    assert_eq!(
        key(&mut engine, ENTER).as_deref(),
        Some("請稍候，我幫您確認。")
    );
    assert!(dir.engine().full_width());
}

#[test]
fn mixed_english_and_punctuation_stay_in_preedit_until_enter() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    assert!(engine.full_width());
    // 中文 + 標點 + Shift 大寫混打 + 空白 + 中文 + 標點：全程保留底線直到 Enter
    type_keys(&mut engine, "su3cl3");
    assert_eq!(engine.press(0xbc, true, false), None);
    assert_preedit(&engine, "你好，", 3, 3);
    assert_eq!(engine.press(b'A'.into(), true, false), None);
    assert_eq!(engine.press(b'P'.into(), true, false), None);
    assert_eq!(engine.press(b'I'.into(), true, false), None);
    // 剛打完英文後按空白保留底線不中斷
    assert_eq!(key(&mut engine, 0x20), None);
    assert_preedit(&engine, "你好，API ", 7, 7);
    type_keys(&mut engine, "5j/ eji6");
    assert_eq!(engine.press(0xbf, true, false), None);
    assert_preedit(&engine, "你好，API 中國？", 10, 10);
    // 單按 Backspace 可刪掉標點
    key(&mut engine, BACKSPACE);
    assert_preedit(&engine, "你好，API 中國", 9, 9);
    assert_eq!(engine.press(0xbe, false, true), None);
    assert_preedit(&engine, "你好，API 中國。", 10, 10);
    assert_eq!(key(&mut engine, ENTER).as_deref(), Some("你好，API 中國。"));
    assert_eq!(engine.preedit(), None);
}

#[test]
fn down_on_brackets_lists_related_symbols_and_replaces_only_that_one() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    type_keys(&mut engine, "su3");
    key(&mut engine, 0xDB);
    key(&mut engine, 0xDD);
    assert_preedit(&engine, "你「」", 3, 3);
    key(&mut engine, DOWN);
    assert_preedit(&engine, "你「」", 2, 3);
    let popup = engine.inline_popup();
    assert!(popup.starts_with("▶ 1. 」\n  2. 』\n  3. ）"), "{popup}");
    key(&mut engine, b'2'.into());
    assert_preedit(&engine, "你「』", 3, 3);
    key(&mut engine, LEFT);
    key(&mut engine, DOWN);
    assert!(engine.inline_popup().starts_with("▶ 1. 「\n  2. 『"));
    key(&mut engine, DOWN);
    key(&mut engine, ENTER);
    assert_preedit(&engine, "你『』", 2, 2);
    key(&mut engine, DOWN);
    key(&mut engine, ESC);
    assert_eq!(key(&mut engine, ENTER).as_deref(), Some("你『』"));
    assert!(!dir.0.join("selection-memory.txt").exists());
}

#[test]
fn every_punctuation_key_is_sent_alone_and_offers_choices_inside_a_sentence() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    let mut sent_alone = 0;
    for _ in 0..2 {
        for vk in (0x30..=0x39).chain(0xBA..=0xC0).chain(0xDB..=0xDE) {
            for (shift, ctrl) in [(false, false), (true, false), (false, true), (true, true)] {
                engine.clear();
                if !engine.wants(vk, shift, ctrl) {
                    continue;
                }
                let Some(sent) = engine.press(vk, shift, ctrl) else {
                    continue;
                };
                assert_eq!(engine.preedit(), None, "{sent} 不該留底線");
                assert!(engine.inline_popup().is_empty());
                assert!(!engine.wants(DOWN, false, false) && !engine.wants(ENTER, false, false));
                sent_alone += 1;

                type_keys(&mut engine, "su3");
                assert_eq!(engine.press(vk, shift, ctrl), None);
                let before = engine.preedit().unwrap();
                assert_eq!(before.text, format!("你{sent}"));
                key(&mut engine, DOWN);
                let count = engine.inline_popup().lines().count();
                assert!(count > 1, "{sent} 沒有候選");
                assert_eq!(engine.preedit().unwrap().text, before.text);
            }
        }
        engine.clear();
        engine.toggle_width();
    }
    assert!(sent_alone > 60, "{sent_alone}");
}

#[test]
fn leading_capitals_are_sent_at_once_but_stay_inside_a_sentence() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    for (vk, expected) in [(b'A', "A"), (b'I', "I")] {
        assert_eq!(
            engine.press(vk.into(), true, false).as_deref(),
            Some(expected)
        );
        assert_eq!(engine.preedit(), None);
    }
    assert!(!engine.wants(0x20, false, false), "空白直接交給應用程式");
    type_keys(&mut engine, "su3");
    assert_eq!(engine.press(b'A'.into(), true, false), None);
    assert_eq!(key(&mut engine, 0x20), None);
    assert_eq!(key(&mut engine, ENTER).as_deref(), Some("你A "));
    // 只打了注音、還沒成字也算組字中。
    type_keys(&mut engine, "s");
    assert_eq!(engine.press(b'A'.into(), true, false), None);
    assert_preedit(&engine, "ㄋA", 2, 2);
}

#[test]
fn leading_punctuation_keeps_the_context_for_the_next_word() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    type_keys(&mut engine, "au/6wu0 ");
    assert_eq!(key(&mut engine, ENTER).as_deref(), Some("明天"));
    assert!(engine.press(0xBC, true, false).is_some());
    engine.set_private(true);
    assert!(engine.press(0xBC, true, false).is_some());
    engine.set_private(false);
    type_keys(&mut engine, "y94vu. ");
    assert_eq!(engine.view(), "在修", "私密期間送出的標點不能留下前文");
}

#[test]
fn navigation_without_choices_never_drops_the_composition() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    for vk in [UP, DOWN, LEFT, RIGHT, PAGE_UP, PAGE_DOWN] {
        assert!(!engine.wants(vk, false, false));
    }
    type_keys(&mut engine, "su3");
    engine.press(b'A'.into(), true, false);
    for vk in [DOWN, UP, PAGE_UP, PAGE_DOWN] {
        key(&mut engine, vk);
        assert_preedit(&engine, "你A", 2, 2);
    }
    engine.clear();
    type_keys(&mut engine, "5j");
    for vk in [DOWN, LEFT, RIGHT, PAGE_UP, PAGE_DOWN] {
        key(&mut engine, vk);
        assert_preedit(&engine, "ㄓㄨ", 2, 2);
    }
}

#[test]
fn shift_switch_preserves_unfinished_input_and_picker() {
    let dir = DataDir::sample();
    let mut engine = dir.engine();
    assert!(engine.can_switch_language());
    type_keys(&mut engine, "5j/");
    assert!(!engine.can_switch_language());
    type_keys(&mut engine, " eji6");
    assert!(engine.can_switch_language());
    key(&mut engine, DOWN);
    assert!(!engine.can_switch_language());
    key(&mut engine, ESC);
    key(&mut engine, ESC);
    type_keys(&mut engine, ";;");
    assert!(!engine.can_switch_language());
}

fn assert_preedit(engine: &Engine, text: &str, start: usize, end: usize) {
    assert_eq!(
        engine.preedit(),
        Some(Preedit {
            text: text.into(),
            start,
            end,
        })
    );
}

#[test]
fn inline_caret_and_escape_follow_composition() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    assert_eq!(engine.preedit(), None);
    type_keys(&mut engine, "5j/");
    assert_preedit(&engine, "ㄓㄨㄥ", 3, 3);
    type_keys(&mut engine, " eji6");
    assert_preedit(&engine, "中國", 2, 2);
    key(&mut engine, LEFT);
    assert_preedit(&engine, "中國", 1, 1);
    key(&mut engine, RIGHT);
    assert_preedit(&engine, "中國", 2, 2);
    key(&mut engine, LEFT);
    type_keys(&mut engine, "j");
    assert_preedit(&engine, "中ㄨ國", 2, 2);
    key(&mut engine, ESC);
    assert_preedit(&engine, "中國", 1, 1);
    key(&mut engine, ESC);
    assert_eq!(engine.preedit(), None);
}

#[test]
fn inline_selection_tracks_the_replacement_inside_a_sentence() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    type_keys(&mut engine, "5j/ eji6ji3");
    key(&mut engine, LEFT);
    key(&mut engine, DOWN);
    assert_preedit(&engine, "中國我", 0, 2);
    let popup = engine.inline_popup();
    assert_eq!(popup, engine.view().split_once('\n').unwrap().1);
    let choice = popup
        .lines()
        .position(|line| {
            let (_, text) = line.split_once(". ").unwrap();
            text != "國" && text.chars().count() == 1
        })
        .unwrap();
    for _ in 0..choice {
        key(&mut engine, DOWN);
    }
    assert_preedit(&engine, "中國我", 1, 2);
    key(&mut engine, ESC);
    assert_preedit(&engine, "中國我", 2, 2);
    assert!(engine.inline_popup().is_empty());
    key(&mut engine, DOWN);
    key(&mut engine, b'1' as u16 + choice as u16);
    assert_ne!(engine.preedit().unwrap().text, "中國我");
    assert!(engine.preedit().unwrap().text.starts_with('中'));
    assert!(engine.preedit().unwrap().text.ends_with('我'));
}

fn select_popup_text(engine: &mut Engine, expected: &str) {
    loop {
        let popup = engine.inline_popup();
        if let Some(index) = popup.lines().position(|line| {
            line.split_once(". ")
                .is_some_and(|(_, text)| text == expected)
        }) {
            key(engine, b'1' as u16 + index as u16);
            return;
        }
        key(engine, PAGE_DOWN);
        assert_ne!(popup, engine.inline_popup(), "未找到候選 {expected}");
    }
}

#[test]
fn inline_selection_counts_supplementary_characters_in_utf16() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    type_keys(&mut engine, "m/35j; ");
    key(&mut engine, DOWN);
    select_popup_text(&mut engine, "👙");
    type_keys(&mut engine, "ji3");
    assert_preedit(&engine, "👙我", 3, 3);
    key(&mut engine, LEFT);
    assert_preedit(&engine, "👙我", 2, 2);
    key(&mut engine, DOWN);
    assert_preedit(&engine, "👙我", 0, 2);
    key(&mut engine, ESC);
    key(&mut engine, LEFT);
    type_keys(&mut engine, "j");
    key(&mut engine, ESC);
    assert_preedit(&engine, "👙我", 2, 2);
}

#[test]
fn mixes_ascii_and_bopomofo_until_enter_and_edits_the_ascii_segment() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    assert!(engine.can_switch_language());
    assert!(!engine.wants(16, false, false));
    type_keys(&mut engine, "5j/ ");
    assert_eq!(key(&mut engine, 16), None);
    assert!(engine.english_segment());
    type_keys(&mut engine, "bug 12");
    key(&mut engine, LEFT);
    key(&mut engine, BACKSPACE);
    assert_eq!(engine.press(b'A'.into(), true, false), None);
    key(&mut engine, RIGHT);
    assert_preedit(&engine, "中bug A2", 7, 7);
    assert_eq!(key(&mut engine, 16), None);
    assert!(!engine.english_segment());
    assert_eq!(engine.press(b'B'.into(), true, false), None);
    type_keys(&mut engine, "eji6");
    assert_eq!(key(&mut engine, ENTER).as_deref(), Some("中bug A2B國"));
    assert!(!engine.english_segment());
    assert_eq!(engine.preedit(), None);

    type_keys(&mut engine, "e");
    assert_eq!(key(&mut engine, 16), None);
    type_keys(&mut engine, "ok");
    assert_preedit(&engine, "ㄍok", 3, 3);
    assert_eq!(key(&mut engine, ENTER).as_deref(), Some("ㄍok"));
}

#[test]
fn partial_prediction_adopts_only_the_suffix() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    type_keys(&mut engine, "5j/ e");
    assert_eq!(engine.view(), "中ㄍ");
    key(&mut engine, TAB);
    key(&mut engine, TAB);
    assert_preedit(&engine, "中ㄍ", 2, 2);
    assert!(engine.inline_popup().is_empty());
    key(&mut engine, BACKSPACE);
    type_keys(&mut engine, "e");
    assert!(suggestions(&engine).iter().any(|item| item == "國"));
    key(&mut engine, TAB);
    assert!(engine
        .inline_popup()
        .lines()
        .any(|line| line.ends_with('國')));
    key(&mut engine, ESC);
    assert_preedit(&engine, "中ㄍ", 2, 2);
    assert!(engine.inline_popup().is_empty());
    type_keys(&mut engine, "ji6");
    assert_preedit(&engine, "中國", 2, 2);
    key(&mut engine, ESC);

    type_keys(&mut engine, "5j/ e");
    key(&mut engine, TAB);
    select_popup_text(&mut engine, "國");
    assert_preedit(&engine, "中國", 2, 2);
    key(&mut engine, DOWN);
    assert_preedit(&engine, "中國", 0, 2);
    key(&mut engine, ESC);
    assert_eq!(key(&mut engine, ENTER).as_deref(), Some("中國"));

    type_keys(&mut engine, "5j/ e");
    key(&mut engine, TAB);
    assert_eq!(key(&mut engine, ENTER), None);
    assert!(engine.preedit().unwrap().text.starts_with('中'));
    assert!(key(&mut engine, ENTER).is_some());

    type_keys(&mut engine, "5j/ e");
    key(&mut engine, TAB);
    type_keys(&mut engine, "ji6");
    assert_preedit(&engine, "中國", 2, 2);
    assert!(engine.inline_popup().contains("⇥ 中國大陸"));
}

fn suggestions(engine: &Engine) -> Vec<String> {
    let items: Vec<_> = engine
        .inline_popup()
        .lines()
        .map(|line| line.strip_prefix("⇥ ").unwrap().to_owned())
        .collect();
    assert!((1..=9).contains(&items.len()));
    for (i, item) in items.iter().enumerate() {
        assert!(!items[..i].contains(item));
    }
    items
}

#[test]
fn completed_readings_offer_replacements_and_continuations_without_committing() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    type_keys(&mut engine, "su3cl3");
    assert_preedit(&engine, "你好", 2, 2);
    let items = suggestions(&engine);
    assert!(items.iter().any(|item| item == "妳好"));
    assert!(items.iter().any(|item| item == "你好嗎"));
    assert_eq!(
        engine.popup_text(false),
        format!("你好\n{}", engine.inline_popup())
    );
    assert!(!items.iter().any(|item| item == "你好"));
    key(&mut engine, UP);
    assert!(engine.inline_popup().starts_with("▶ 1. "));
    key(&mut engine, RIGHT);
    assert_eq!(key(&mut engine, ENTER), None);
    assert_eq!(engine.view(), items[1]);
    assert!(engine.inline_popup().is_empty());
    assert_eq!(key(&mut engine, ENTER).as_ref(), Some(&items[1]));

    type_keys(&mut engine, "su3cl3");
    key(&mut engine, TAB);
    select_popup_text(&mut engine, "你好嗎");
    assert_preedit(&engine, "你好嗎", 3, 3);
    key(&mut engine, DOWN);
    assert_preedit(&engine, "你好嗎", 0, 3);
    key(&mut engine, ESC);
    assert_eq!(key(&mut engine, ENTER).as_deref(), Some("你好嗎"));
    let mut next = dir.engine();
    type_keys(&mut next, "su3cl3");
    assert_eq!(suggestions(&next)[0], "你好嗎");
    assert!(!dir.0.join("phrases.txt").exists());
    assert!(dir.0.join("selection-memory.txt").exists());
}

#[test]
fn completed_predictions_respect_cursor_cancel_and_typing() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    type_keys(&mut engine, "5j/ eji6");
    let items = suggestions(&engine);
    assert!(items.iter().any(|item| item == "中國大陸"));
    key(&mut engine, LEFT);
    assert_preedit(&engine, "中國", 1, 1);
    assert!(engine.inline_popup().is_empty());
    key(&mut engine, UP);
    assert_preedit(&engine, "中國", 1, 1);
    key(&mut engine, RIGHT);
    assert_eq!(suggestions(&engine), items);
    key(&mut engine, UP);
    key(&mut engine, DOWN);
    key(&mut engine, ESC);
    assert_preedit(&engine, "中國", 2, 2);
    assert!(engine.inline_popup().is_empty());
    type_keys(&mut engine, "su3cl3");
    key(&mut engine, TAB);
    type_keys(&mut engine, "ji3");
    assert_eq!(key(&mut engine, ENTER).as_deref(), Some("中國你好我"));
}

#[test]
fn completed_prediction_keys_follow_the_current_input_and_setting() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    type_keys(&mut engine, "su3cl3");
    let mask: Vec<_> = (0..1024)
        .map(|k| engine.wants(k & 255, k & 256 != 0, k & 512 != 0))
        .collect();
    for vk in [UP, TAB] {
        assert!(mask[usize::from(vk)]);
        assert_kept(&mut engine, vk, true, false);
    }
    key(&mut engine, TAB);
    engine.toggle_prediction();
    assert!(engine.inline_popup().is_empty());
    key(&mut engine, UP);
    assert_preedit(&engine, "你好", 2, 2);
    assert!(engine.inline_popup().is_empty());
    assert_kept(&mut engine, TAB, false, false);
    engine.toggle_prediction();
    assert!(suggestions(&engine).iter().any(|item| item == "你好嗎"));
    key(&mut engine, BACKSPACE);
    assert_preedit(&engine, "你", 1, 1);
    assert!(suggestions(&engine).iter().any(|item| item == "妳"));
    assert_eq!(key(&mut engine, ENTER).as_deref(), Some("你"));
}

#[test]
fn predictions_only_replace_unfixed_chinese_at_the_end() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    type_keys(&mut engine, "su3");
    key(&mut engine, DOWN);
    select_popup_text(&mut engine, "妳");
    assert!(engine.inline_popup().is_empty());
    type_keys(&mut engine, "cl3");
    assert!(!engine.inline_popup().contains("你好"));
    key(&mut engine, 16);
    type_keys(&mut engine, "ok");
    assert!(engine.inline_popup().is_empty());
    key(&mut engine, 16);
    type_keys(&mut engine, "su3cl3");
    key(&mut engine, TAB);
    select_popup_text(&mut engine, "妳好");
    assert_preedit(&engine, "妳好ok妳好", 6, 6);
    type_keys(&mut engine, "su3cl3");
    key(&mut engine, UP);
    select_popup_text(&mut engine, "你好嗎");
    assert_eq!(key(&mut engine, ENTER).as_deref(), Some("妳好ok妳好你好嗎"));
}

#[test]
fn mixed_input_and_prediction_switches_reload_across_instances() {
    let dir = DataDir::new();
    let mut settings = dir.engine();
    let mut engine = dir.engine();
    assert!(engine.mixed_input() && engine.prediction());
    settings.toggle_mixed_input();
    settings.toggle_prediction();
    engine.refresh_mode();
    assert!(!engine.mixed_input() && !engine.prediction());
    assert!(!dir.engine().mixed_input() && !dir.engine().prediction());
    type_keys(&mut engine, "5j/ e");
    assert_kept(&mut engine, TAB, false, false);
    assert!(!engine.wants(16, false, false));
    assert_kept(&mut engine, b'A'.into(), true, false);
    assert!(engine.inline_popup().is_empty());
    settings.toggle_mixed_input();
    settings.toggle_prediction();
    engine.refresh_mode();
    assert!(engine.mixed_input() && engine.prediction());
    assert!(engine.wants(TAB, false, false));
}

#[test]
fn inline_popup_preserves_phrase_picker_and_shows_notices_during_composition() {
    let dir = DataDir::sample();
    let mut engine = dir.engine();
    type_keys(&mut engine, ";;wait");
    assert_eq!(engine.preedit(), None);
    assert_eq!(engine.inline_popup(), engine.view());
    assert_eq!(
        key(&mut engine, ENTER).as_deref(),
        Some("請稍候，我幫您確認。")
    );
    type_keys(&mut engine, "5j/ eji6");
    fs::create_dir(dir.0.join("autoselect.txt")).unwrap();
    engine.toggle_auto_select();
    assert_preedit(&engine, "中國", 2, 2);
    assert_eq!(engine.inline_popup(), "無法儲存自動選字設定");
}

#[test]
fn semicolons_are_bopomofo_and_open_phrase_search() {
    let dir = DataDir::sample();
    let mut engine = dir.engine();
    type_keys(&mut engine, ";");
    assert_eq!(engine.view(), "ㄤ");
    assert_kept(&mut engine, SEMICOLON, false, true);
    type_keys(&mut engine, ";wait");
    assert!(engine.view().contains("稍候"));
    assert_eq!(
        key(&mut engine, ENTER).as_deref(),
        Some("請稍候，我幫您確認。")
    );
    assert!(!engine.wants(ENTER, false, false));
    type_keys(&mut engine, "5;");
    assert_eq!(engine.view(), "ㄓㄤ");
}

#[cfg(windows)]
#[test]
fn searches_edited_bom_file_by_bopomofo_and_inserts_multiline_text() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    fs::write(
        dir.0.join("phrases.txt"),
        "\u{feff}hi|問候|您好\r\nwait|稍候|請稍候\\n謝謝|測試。\r\n",
    )
    .unwrap();
    engine.toggle();
    assert!(engine.wants(SEMICOLON, false, true));
    engine.press(SEMICOLON, false, true);
    key(&mut engine, TAB);
    type_keys(&mut engine, "gl");
    assert!(!engine.view().contains("hi ·"));
    assert!(engine.view().contains("wait · 稍候  请稍候 ↵ 谢谢|测试。"));
    assert_eq!(
        key(&mut engine, ENTER).as_deref(),
        Some("请稍候\n谢谢|测试。")
    );
}

#[test]
fn editor_round_trip_reaches_the_live_picker_and_preserves_legacy_lines() {
    use juling_engine::library::{Entry, Library};
    let dir = DataDir::new();
    let path = dir.0.join("phrases.txt");
    let old = "\u{feff}# 分類\r\nHi|問候|早安\\n您好\r\n\r\n# 提醒\n";
    fs::write(&path, old).unwrap();
    let mut engine = dir.engine();
    let mut library = Library::open_at(dir.0.clone()).unwrap();
    assert_eq!(library.entries()[0].text, "早安\n您好");
    let code = library.suggest_code();
    let new = Entry {
        code: String::new(),
        title: "確認".into(),
        text: "請稍候\r\n謝謝|測試".into(),
    };
    assert_eq!(library.save(None, new).unwrap(), 1);
    assert!(fs::read_to_string(&path).unwrap().starts_with(old));
    let mut library = Library::open_at(dir.0.clone()).unwrap();
    assert_eq!(library.entries()[1].code, code);
    type_keys(&mut engine, &format!(";;{code}"));
    assert_eq!(
        key(&mut engine, ENTER).as_deref(),
        Some("請稍候\n謝謝|測試")
    );
    let mut copy = library.entries()[1].clone();
    copy.code = library.suggest_code();
    let ix = library.save(None, copy.clone()).unwrap();
    copy.text = "編輯內容".into();
    library.save(Some(ix), copy.clone()).unwrap();
    library.delete(1).unwrap();
    assert_eq!(
        &Library::open_at(dir.0.clone()).unwrap().entries()[1],
        &copy
    );
    library.delete(1).unwrap();
    library.delete(0).unwrap();
    assert!(Library::open_at(dir.0.clone())
        .unwrap()
        .entries()
        .is_empty());
    assert_eq!(library.save(None, copy).unwrap(), 0);
}

#[test]
fn editor_rejects_invalid_or_stale_writes() {
    use juling_engine::library::Library;
    let dir = DataDir::sample();
    let path = dir.0.join("phrases.txt");
    let mut editor = Library::open_at(dir.0.clone()).unwrap();
    let mut other = Library::open_at(dir.0.clone()).unwrap();
    let old = fs::read(&path).unwrap();
    let mut entry = editor.entries()[0].clone();
    entry.code = "HI".into();
    assert!(editor.save(None, entry.clone()).is_err());
    entry.code = "new".into();
    entry.title = " ".into();
    assert!(editor.save(None, entry.clone()).is_err());
    entry.title = "標題".into();
    entry.text = " ".into();
    assert!(editor.save(None, entry.clone()).is_err());
    entry.text = "a".repeat(1024 * 1024);
    assert!(editor.save(None, entry).is_err());
    assert_eq!(fs::read(&path).unwrap(), old);
    editor.delete(0).unwrap();
    assert!(other.delete(1).is_err());
    assert_eq!(other.entries().len(), 3);
    assert_eq!(
        Library::open_at(dir.0.clone()).unwrap().entries(),
        editor.entries()
    );
    fs::write(&path, "損壞的原始內容").unwrap();
    let broken = Library::open_at(dir.0.clone()).unwrap();
    assert!(broken.entries()[0].code.is_empty());
    assert_eq!(broken.entries()[0].text, "損壞的原始內容");
    assert!(editor.delete(0).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "損壞的原始內容");
}

#[test]
fn export_selected_or_all_round_trips_only_shared_categories() {
    use juling_engine::library::Library;
    let dir = DataDir::new();
    let receiver = DataDir::new();
    let path = dir.0.join("分享.txt");
    fs::write(
        dir.0.join("phrases.txt"),
        "# 個人註解\nhi|問候|您好\nbad row\nbye|再見|下次\\n見|保留\nHI|重複|不要分享",
    )
    .unwrap();
    let mut lib = Library::open_at(dir.0.clone()).unwrap();
    lib.organize(&[0, 2], Some("客服|夜班"), Some(true))
        .unwrap();
    assert!(lib.export(&path, &[1, 3]).is_err());
    assert!(lib.export(&path, &[0, 99]).is_err());
    assert!(!path.exists());
    assert_eq!(lib.export(&path, &[2, 2, 1]).unwrap(), 1);
    assert!(lib.export(&path, &[]).is_err());
    let content = fs::read_to_string(&path).unwrap();
    assert_eq!(
        content,
        "\u{feff}# JuLing-category\tbye\t客服|夜班\r\nbye|再見|下次\\n見|保留\r\n"
    );
    let all = dir.0.join("全部.txt");
    assert_eq!(lib.export(&all, &[]).unwrap(), 2);
    fs::write(receiver.0.join("phrases.txt"), "hi|自訂|原文").unwrap();
    let mut other = Library::open_at(receiver.0.clone()).unwrap();
    other.organize(&[0], Some("個人"), Some(true)).unwrap();
    let stale = other.preview_import(&path).unwrap();
    other.organize(&[0], Some("自己"), None).unwrap();
    assert!(other.apply_import(stale).is_err());
    let plan = other.preview_import(&all).unwrap();
    assert_eq!((plan.added, plan.skipped), (1, 1));
    other.apply_import(plan).unwrap();
    let other = Library::open_at(receiver.0.clone()).unwrap();
    assert_eq!(other.entries()[0].text, "原文");
    assert_eq!(other.category(0), "自己");
    assert!(other.starred(0));
    assert_eq!(other.entries()[1], lib.entries()[2]);
    assert_eq!(other.category(1), "客服|夜班");
    assert!(!other.starred(1));
    assert!(lib.starred(2));
    for invalid in ["全部", "客服\t1", "客服\n# JuLing-category\tbye\t重複"] {
        fs::write(
            &all,
            format!("# JuLing-category\tBYE\t{invalid}\nbye|標題|內容"),
        )
        .unwrap();
        assert!(other.preview_import(&all).is_err());
    }
}

#[test]
fn import_previews_a_snapshot_and_never_replaces_existing_replies() {
    use juling_engine::library::Library;
    let dir = DataDir::new();
    let path = dir.0.join("phrases.txt");
    let incoming = dir.0.join("incoming.txt");
    fs::write(&path, "\u{feff}hi|問候|您好").unwrap();
    fs::write(&incoming, "\u{feff}# 一般\nHI|新標題|別的內容\nfirst|問候|您好\nbye|再見|下次\\n見\nbye|重複|跳過\nend|相同|下次\\n見").unwrap();
    let mut lib = Library::open_at(dir.0.clone()).unwrap();
    let old = fs::read(&path).unwrap();
    let plan = lib.preview_import(&incoming).unwrap();
    assert_eq!((plan.added, plan.skipped), (1, 4));
    assert_eq!(fs::read(&path).unwrap(), old);
    fs::write(&incoming, "壞掉的資料").unwrap();
    assert!(lib.preview_import(&incoming).is_err());
    lib.apply_import(plan).unwrap();
    assert_eq!(lib.entries()[0].text, "您好");
    assert_eq!(lib.entries()[1].text, "下次\n見");
    let plan = lib.preview_import(&path).unwrap();
    assert_eq!((plan.added, plan.skipped), (0, 2));
    assert_eq!(
        Library::open_at(dir.0.clone()).unwrap().entries(),
        lib.entries()
    );
    fs::write(&incoming, "abc|標題|新資料\n").unwrap();
    let stale = lib.preview_import(&incoming).unwrap();
    lib.delete(0).unwrap();
    assert!(lib.apply_import(stale).is_err());
    assert_eq!(lib.entries().len(), 1);
    fs::write(&incoming, "x".repeat(1024 * 1024 + 1)).unwrap();
    assert!(lib.preview_import(&incoming).is_err());
}

#[test]
fn appending_to_legacy_cr_and_invalid_imports_leave_original_messages_intact() {
    use juling_engine::library::{Entry, Library};
    let dir = DataDir::new();
    let path = dir.0.join("phrases.txt");
    fs::write(&path, "qa|問候|您好\r").unwrap();
    let mut library = Library::open_at(dir.0.clone()).unwrap();
    let mut entry = Entry {
        title: "回覆".into(),
        text: "換行\0".into(),
        ..Entry::default()
    };
    assert!(library
        .save(None, entry.clone())
        .unwrap_err()
        .contains("回覆內容"));
    entry.text = "收到".into();
    library.save(None, entry).unwrap();
    assert_eq!(library.entries()[0].text, "您好");
    let input = dir.0.join("invalid.txt");
    fs::write(&input, "不是話術檔").unwrap();
    let error = library.preview_import(&input).err().unwrap();
    assert!(error.contains("匯入檔"));
    assert_eq!(
        Library::open_at(dir.0.clone()).unwrap().entries(),
        library.entries()
    );
}

#[test]
fn editor_locks_and_codes_survive_multiple_pages() {
    use juling_engine::library::Library;
    let dir = DataDir::new();
    let data: String = ('a'..='z').map(|c| format!("q{c}|標題|回覆\n")).collect();
    fs::write(dir.0.join("phrases.txt"), data).unwrap();
    let mut library = Library::open_at(dir.0.clone()).unwrap();
    let mut entry = library.entries()[0].clone();
    entry.code.clear();
    let guard = fs::File::create(dir.0.join(".phrases.lock")).unwrap();
    guard.lock().unwrap();
    assert!(library.save(None, entry.clone()).is_err());
    assert_eq!(library.entries().len(), 26);
    drop(guard);
    library.save(None, entry).unwrap();
    assert_eq!(library.entries()[26].code, "qaa");
    assert_eq!(library.suggest_code(), "qab");
    let mut engine = dir.engine();
    type_keys(&mut engine, ";;");
    assert!(engine.view().contains("Enter 填入"));
    assert_eq!(key(&mut engine, b'1' as u16).as_deref(), Some("回覆"));
}

#[test]
fn mixed_library_repairs_one_row_at_a_time_and_backs_up_original() {
    use juling_engine::library::Library;
    let dir = DataDir::new();
    let path = dir.0.join("phrases.txt");
    let original = "\u{feff}# 註解\r\nhi|原本|第一筆\r\n HI |第二|第二筆\\n新行\r\n沒有分隔符\nok||缺標題\nok|正常|最後一筆";
    fs::write(&path, original).unwrap();
    let mut editor = Library::open_at(dir.0.clone()).unwrap();
    assert_eq!(editor.entries().len(), 5);
    assert!(editor.entries()[1..4].iter().all(|e| e.code.is_empty()));
    assert_eq!(editor.entries()[1].text, "第二筆\n新行");
    assert_eq!(editor.entries()[2].text, "沒有分隔符");
    assert_eq!(editor.entries()[4].code, "ok");
    let mut engine = dir.engine();
    type_keys(&mut engine, ";;hi");
    assert!(!engine.view().contains("第二"));
    assert_eq!(key(&mut engine, ENTER).as_deref(), Some("第一筆"));
    type_keys(&mut engine, ";;ok");
    assert_eq!(key(&mut engine, ENTER).as_deref(), Some("最後一筆"));
    assert!(editor.delete(0).is_err());
    let mut first = editor.entries()[0].clone();
    first.code = "changed".into();
    assert!(editor.save(Some(0), first).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
    let backups = || {
        fs::read_dir(&dir.0)
            .unwrap()
            .flatten()
            .filter(|f| {
                f.file_name()
                    .to_string_lossy()
                    .starts_with("phrases-recovery-")
            })
            .map(|f| fs::read_to_string(f.path()).unwrap())
            .collect::<Vec<_>>()
    };
    assert!(backups().is_empty());
    editor.save(Some(1), editor.entries()[1].clone()).unwrap();
    assert_eq!(backups(), [original]);
    assert_eq!(editor.entries()[1].code, "qa");
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        original.replace(" HI ", "qa")
    );
    type_keys(&mut engine, ";;qa");
    assert_eq!(key(&mut engine, ENTER).as_deref(), Some("第二筆\n新行"));
    editor.delete(2).unwrap();
    let snapshots = backups();
    assert_eq!(snapshots.len(), 2);
    assert!(snapshots.contains(&original.to_owned()));
    assert!(snapshots.contains(&original.replace(" HI ", "qa")));
    assert!(Library::open_at(dir.0.clone()).unwrap().entries()[2]
        .code
        .is_empty());
}

#[test]
fn no_starters_and_marks_follow_edits_but_not_reused_codes() {
    use juling_engine::library::Library;
    let blank = DataDir::new();
    assert!(Library::open_at(blank.0.clone())
        .unwrap()
        .entries()
        .is_empty());
    let dir = DataDir::sample();
    let open = || Library::open_at(dir.0.clone()).unwrap();
    let mut editor = open();
    let mut stale = open();
    assert!(editor.categories().is_empty());
    assert!(editor.organize(&[0, 1], Some("全部"), None).is_err());
    editor
        .organize(&[0, 1], Some(" 入金 "), Some(true))
        .unwrap();
    assert!(stale.delete_many(&[0, 2]).is_err());
    assert!(stale.organize(&[0], None, Some(true)).is_err());
    let old = editor.entries()[0].clone();
    let mut renamed = old.clone();
    renamed.code = "hello".into();
    editor.save(Some(0), renamed).unwrap();
    editor.save(None, old).unwrap();
    let mut editor = open();
    assert_eq!(editor.categories(), ["入金"]);
    assert!(editor.starred(0) && editor.starred(1) && !editor.starred(3));
    assert_eq!(editor.category(0), "入金");
    assert_eq!(editor.category(3), "");
    let before = fs::read(dir.0.join("phrases.txt")).unwrap();
    assert!(editor.delete_many(&[0, 4]).is_err());
    assert!(editor.delete_many(&[]).is_err());
    editor.delete_many(&[1, 0, 0]).unwrap();
    assert_eq!(open().entries().len(), 2);
    assert_eq!(open().entries()[0].code, "bye");
    assert!(open().categories().is_empty());
    let backup = fs::read_dir(&dir.0)
        .unwrap()
        .flatten()
        .find(|f| {
            f.file_name()
                .to_string_lossy()
                .starts_with("phrases-recovery-")
        })
        .unwrap();
    assert_eq!(fs::read(backup.path()).unwrap(), before);
    let name = backup
        .file_name()
        .to_string_lossy()
        .replace("phrases-", "phrase-groups-");
    assert!(fs::read_to_string(dir.0.join(name))
        .unwrap()
        .contains("入金"));
}

#[test]
fn deleting_duplicate_codes_together_and_handling_corrupt_groups() {
    use juling_engine::library::Library;
    let dir = DataDir::new();
    let file = dir.0.join("phrases.txt");
    fs::write(&file, "# a\nhi|一|一\nHI|二|二\nbye|三|三").unwrap();
    let mut editor = Library::open_at(dir.0.clone()).unwrap();
    assert!(editor.delete_many(&[0]).is_err());
    editor.delete_many(&[0, 1]).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "# a\nbye|三|三");
    let metadata = dir.0.join("phrase-groups.txt");
    fs::write(&metadata, "壞檔").unwrap();
    assert!(editor.delete_many(&[0]).is_err());
    assert!(Library::open_at(dir.0.clone()).is_err());
    let mut engine = dir.engine();
    type_keys(&mut engine, ";;bye");
    assert_eq!(key(&mut engine, ENTER).as_deref(), Some("三"));
    assert_eq!(fs::read_to_string(metadata).unwrap(), "壞檔");
}

#[test]
fn organizing_an_incomplete_library_preserves_the_original_and_rejects_duplicate_marks() {
    use juling_engine::library::Library;
    let dir = DataDir::new();
    let path = dir.0.join("phrase-groups.txt");
    let original = "hi|問候|您好\nwait||請稍候\n";
    let groups = "hi\t1\t入金\nwait\t1\t其他\n";
    fs::write(dir.0.join("phrases.txt"), original).unwrap();
    fs::write(&path, groups).unwrap();
    let mut library = Library::open_at(dir.0.clone()).unwrap();
    library.organize(&[0], Some("出金"), None).unwrap();
    let snapshots: Vec<_> = fs::read_dir(&dir.0)
        .unwrap()
        .flatten()
        .filter(|f| f.file_name().to_string_lossy().contains("-recovery-"))
        .map(|f| fs::read_to_string(f.path()).unwrap())
        .collect();
    assert!(snapshots.contains(&original.to_owned()) && snapshots.contains(&groups.to_owned()));
    fs::write(&path, "hi\t0\t\nhi\t1\t入金\n").unwrap();
    assert!(Library::open_at(dir.0.clone()).is_err());
}

#[test]
fn picker_filters_preserve_query_and_refresh_on_open() {
    use juling_engine::library::Library;
    let dir = DataDir::sample();
    let mut library = Library::open_at(dir.0.clone()).unwrap();
    library.organize(&[1], Some("查詢"), Some(true)).unwrap();
    let mut engine = dir.engine();
    type_keys(&mut engine, ";;");
    assert!(engine.view().contains("wait · ★ 稍候"));
    assert_eq!(
        key(&mut engine, ENTER).as_deref(),
        Some("請稍候，我幫您確認。")
    );
    engine.press(SEMICOLON, false, true);
    key(&mut engine, RIGHT);
    assert!(engine.view().contains("★ 星號"));
    type_keys(&mut engine, "hi");
    assert!(engine.view().contains("找不到話術"));
    key(&mut engine, LEFT);
    assert_eq!(key(&mut engine, ENTER).as_deref(), Some("您好"));
    type_keys(&mut engine, ";;");
    key(&mut engine, LEFT);
    assert!(engine.view().contains("未分類") && !engine.view().contains("wait"));
    key(&mut engine, LEFT);
    assert!(engine.view().contains("← 查詢 →"));
    key(&mut engine, ESC);
    library.delete_many(&[1]).unwrap();
    type_keys(&mut engine, ";;");
    assert!(!engine.view().contains("查詢") && !engine.view().contains("wait"));
}

#[test]
fn handles_phrase_pages_no_match_and_invalid_file() {
    let dir = DataDir::new();
    let mut engine = dir.engine();
    let path = dir.0.join("phrases.txt");
    let phrases: String = ('a'..='k')
        .map(|c| format!("{c}|標題|內容{c}\r\n"))
        .collect();
    fs::write(&path, phrases).unwrap();
    type_keys(&mut engine, ";;z");
    assert!(engine.view().contains("找不到話術"));
    assert_eq!(key(&mut engine, ENTER), None);
    key(&mut engine, BACKSPACE);
    key(&mut engine, PAGE_DOWN);
    assert_eq!(key(&mut engine, b'1'.into()).as_deref(), Some("內容j"));
    type_keys(&mut engine, ";;b");
    key(&mut engine, ESC);
    assert!(engine.view().is_empty());

    let invalid = "# 註解\n無效資料";
    fs::write(&path, invalid).unwrap();
    type_keys(&mut engine, ";;");
    assert!(engine.view().contains("第 2 行"));
    assert!(!engine.wants(ENTER, false, false));
    assert_eq!(fs::read_to_string(&path).unwrap(), invalid);
}
