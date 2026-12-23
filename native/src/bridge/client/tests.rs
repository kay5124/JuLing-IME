use super::*;
use windows::Win32::System::StationsAndDesktops::*;

#[test]
fn status_uses_caps_lock_and_width_independently() {
    assert_eq!(status_label(false, false, false), "半形");
    assert_eq!(status_label(true, false, false), "全形");
    assert_eq!(status_label(false, true, false), "半形 · 大寫");
    assert_eq!(status_label(true, true, false), "全形 · 大寫");
    assert_eq!(status_label(false, false, true), "半形 · 大寫關閉");
}

struct Desktop(HDESK);
impl Desktop {
    fn new() -> Self {
        Self(unsafe {
            CreateDesktopW(
                &channel::desktop_name(),
                None,
                None,
                DESKTOP_CONTROL_FLAGS(0),
                0x10000000,
                None,
            )
            .unwrap()
        })
    }

    fn has_candidate(&self, pid: u32) -> bool {
        self.candidate_size(pid).is_some()
    }

    fn candidate_size(&self, pid: u32) -> Option<(i32, i32)> {
        unsafe extern "system" fn inspect(hwnd: HWND, data: LPARAM) -> BOOL {
            let state = &mut *(data.0 as *mut (u32, Option<(i32, i32)>));
            let mut owner = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut owner));
            if owner == state.0
                && IsWindowVisible(hwnd).as_bool()
                && GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE.0 != 0
            {
                let mut rect = RECT::default();
                if GetWindowRect(hwnd, &mut rect).is_ok() {
                    state.1 = Some((rect.right - rect.left, rect.bottom - rect.top));
                }
            }
            true.into()
        }
        let mut state: (u32, Option<(i32, i32)>) = (pid, None);
        unsafe {
            let _ = EnumDesktopWindows(
                Some(self.0),
                Some(inspect),
                LPARAM((&mut state as *mut _) as isize),
            );
        }
        state.1
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseDesktop(self.0);
        }
    }
}

#[test]
fn legacy_requests_do_not_receive_composition_and_offsets_are_utf16() {
    let mut engine = Engine::new(PathBuf::new());
    engine.press(53, false, false);
    let mut request = Packet::new();
    request.op = PRESS;
    let mut response = request;
    response.flags = ACTIVE;
    assert_eq!(response.preview(&request, &engine), None);
    request.x = INLINE as i32;
    assert_eq!(response.preview(&request, &engine).as_deref(), Some("ㄓ"));
    assert_eq!(response.key, INLINE);
    let text = Some(String::from("😀字"));
    assert!(response.decode_preview(text.clone()).is_err());
    response.x = 2;
    response.y = 3;
    assert_eq!(response.decode_preview(text.clone()).unwrap().start, 2);
    response.y = 4;
    assert!(response.decode_preview(text).is_err());
}

#[test]
fn protocol_key_mask_and_size_are_fixed_across_architectures() {
    let mut p = Packet::new();
    assert!(!p.wants(1024));
    p.keys[127] = 128;
    assert!(p.wants(1023));
    assert_eq!(size_of::<Packet>(), 172);
    assert_eq!(MAX_TEXT, 4194304);
}

#[test]
#[ignore = "runs real child processes in an isolated Windows profile during packaging"]
fn upgrade_without_restarting_host() {
    let desktop = Desktop::new();
    let root = PathBuf::from(std::env::var_os("JULING_SANDBOX").unwrap());
    assert!(root.is_absolute());
    assert_eq!(
        root.parent().unwrap().canonicalize().unwrap(),
        std::env::temp_dir().canonicalize().unwrap()
    );
    assert!(root
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("juling-upgrade-"));
    assert_eq!(
        Some(root.clone().into_os_string()),
        std::env::var_os("APPDATA")
    );
    let dir = juling_engine::library::user_dir().unwrap();
    std::fs::create_dir(&root).unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("phrases.txt"), "hi|測試|第一行\\n第二行").unwrap();
    let current = PathBuf::from(std::env::var_os("JULING_WORKER").unwrap());
    let next = current.with_file_name("examples").join("next_engine.exe");
    let mut rt = Runtime::new(dir.clone());
    let pid = |r: &Runtime| unsafe { GetProcessId(r.remote.as_ref().unwrap().process.0) };
    let press = |r: &mut Runtime, v: u16| {
        assert!(r.wants(v, false, false), "vk={v}");
        r.press(v, false, false).unwrap()
    };
    if let Some(previous) = std::env::var_os("JULING_PREVIOUS_WORKER") {
        rt.remote = Some(Session::start(Path::new(&previous), "0.6.0").unwrap());
        let old = pid(&rt);
        for v in [186, 186] {
            press(&mut rt, v);
        }
        rt.switch(&current, BUILD);
        assert_eq!(pid(&rt), old);
        assert_eq!(press(&mut rt, 13).as_deref(), Some("第一行\n第二行"));
    }
    rt.switch(&current, BUILD);
    let first = pid(&rt);
    assert_eq!(rt.version(), BUILD);
    assert_ne!(first, 0);
    let popup = Popup::default();
    let at = Some(POINT { x: 120, y: 170 });
    rt.feedback(&popup, at, false, true, true).unwrap();
    assert!(desktop.has_candidate(first));
    assert!(!rt.active());
    std::thread::sleep(Duration::from_millis(1250));
    assert!(!desktop.has_candidate(first));
    rt.feedback(&popup, at, false, false, false).unwrap();
    rt.clear();
    assert!(!desktop.has_candidate(first));
    let idle = rt.remote.as_ref().unwrap();
    unsafe {
        SetEvent(idle.pipe.stop.0).unwrap();
        assert_eq!(WaitForSingleObject(idle.process.0, 2000), WAIT_OBJECT_0);
    }
    rt.change(Engine::toggle_width);
    assert!(rt.remote.is_none() && rt.retry.is_none());
    rt.switch(&current, BUILD);
    let first = pid(&rt);
    assert!(!rt.full_width());
    rt.feedback(&popup, at, false, false, false).unwrap();
    assert!(desktop.has_candidate(first));
    rt.clear();
    rt.change(Engine::toggle_width);
    assert!(rt.full_width());
    let marks = dir.join("phrase-groups.txt");
    std::fs::write(dir.join("phrases.txt"), "a|甲|甲\nb|乙|乙").unwrap();
    std::fs::write(&marks, "b\t1\t其他\n").unwrap();
    for v in [186, 186, 39] {
        press(&mut rt, v);
    }
    assert_eq!(press(&mut rt, 13).as_deref(), Some("乙"));
    assert!(rt.press(186, false, true).unwrap().is_none());
    press(&mut rt, 37);
    assert_eq!(press(&mut rt, 13).as_deref(), Some("甲"));
    println!("Worker {BUILD} verified starred and uncategorized replies on both shortcuts");
    std::fs::remove_file(marks).unwrap();
    std::fs::write(dir.join("phrases.txt"), "hi|測試|第一行\\n第二行").unwrap();
    assert!(rt.press(53, false, false).unwrap().is_none());
    assert!(rt.active());
    assert_eq!(rt.preedit().unwrap().text, "ㄓ");
    assert!(rt.can_switch_language());
    rt.show(&popup, Some(POINT { x: 20, y: 20 }), true).unwrap();
    assert!(desktop.has_candidate(first), "prediction hint");
    rt.show(&popup, Some(POINT { x: 20, y: 20 }), false)
        .unwrap();
    assert!(desktop.has_candidate(first));
    rt.switch(&next, "1.0.99");
    assert_eq!(first, pid(&rt));
    for v in [74, 191, 32, 69, 74, 73, 54] {
        assert_eq!(press(&mut rt, v), None);
    }
    assert_eq!(rt.preedit().unwrap().text, "中國");
    assert_eq!(press(&mut rt, b'6'.into()), None);
    assert_eq!(rt.preedit().unwrap().text, "中國");
    rt.show(&popup, Some(POINT { x: 20, y: 20 }), true).unwrap();
    assert!(desktop.has_candidate(first), "complete phrase predictions");
    press(&mut rt, 16);
    assert!(rt.english_segment());
    press(&mut rt, 65);
    assert_eq!(rt.preedit().unwrap().text, "中國a");
    press(&mut rt, 8);
    juling_engine::save_mixed_input(&dir, false).unwrap();
    rt.refresh_mode();
    assert!(!rt.english_segment());
    juling_engine::save_mixed_input(&dir, true).unwrap();
    rt.refresh_mode();
    let displayed_english = rt.english_segment();
    press(&mut rt, 85);
    assert_eq!(rt.preedit().unwrap().text, "中國ㄧ");
    assert!(!displayed_english);
    press(&mut rt, 8);
    press(&mut rt, 16);
    assert!(rt.english_segment());
    press(&mut rt, 16);
    assert!(!rt.english_segment());
    press(&mut rt, 37);
    assert_eq!(rt.preedit().unwrap().start, 1);
    press(&mut rt, 40);
    let selected = rt.preedit().unwrap();
    assert_eq!((selected.start, selected.end), (0, 2));
    rt.show(&popup, Some(POINT { x: 20, y: 20 }), true).unwrap();
    assert!(desktop.has_candidate(first));
    press(&mut rt, 27);
    rt.show(&popup, Some(POINT { x: 20, y: 20 }), true).unwrap();
    assert!(desktop.has_candidate(first), "組字沒有候選仍顯示狀態");
    rt.feedback(&popup, at, true, true, true).unwrap();
    std::thread::sleep(Duration::from_millis(1250));
    assert!(desktop.has_candidate(first), "提示到期不能清掉組字");
    assert_eq!(rt.preedit().unwrap().text, "中國");
    assert_eq!(press(&mut rt, 13).as_deref(), Some("中國"));
    assert!(rt.preedit().is_none());
    assert!(!desktop.has_candidate(first));
    assert!(!rt.active());
    for clear in [false, true] {
        for vk in [65, 85, 191, 54, 87, 85, 48, 32] {
            press(&mut rt, vk);
        }
        assert_eq!(press(&mut rt, 13).as_deref(), Some("明天"));
        if clear {
            rt.clear();
        }
        for vk in [89, 57, 52, 86, 85, 190, 32] {
            press(&mut rt, vk);
        }
        assert_eq!(
            rt.preedit().unwrap().text,
            if clear { "在修" } else { "再修" }
        );
        rt.clear();
    }
    for vk in [83, 85, 51, 67, 76, 51] {
        assert_eq!(press(&mut rt, vk), None);
    }
    assert_eq!(rt.preedit().unwrap().text, "你好");
    let size = |rt: &mut Runtime, worker| {
        rt.show(&popup, Some(POINT { x: 20, y: 20 }), true).unwrap();
        desktop.candidate_size(worker).unwrap()
    };
    let vertical = size(&mut rt, first);
    rt.change(Engine::toggle_horizontal);
    let horizontal = size(&mut rt, first);
    println!("你好 vertical {vertical:?}, horizontal {horizontal:?}");
    assert!(horizontal.0 > vertical.0 && horizontal.1 < vertical.1);
    juling_engine::save_horizontal(&dir, false).unwrap();
    rt.refresh_mode();
    assert_eq!(size(&mut rt, first), vertical);
    assert_eq!(press(&mut rt, 9), None);
    assert_eq!(press(&mut rt, 13), None);
    let adopted = rt.preedit().unwrap().text;
    assert_eq!(adopted, "妳好");
    assert_eq!(press(&mut rt, 13), Some(adopted));
    let deadline = Instant::now() + Duration::from_secs(3);
    while !dir.join("selection-memory.txt").exists() {
        assert!(Instant::now() < deadline, "選字記憶未寫入");
        std::thread::sleep(Duration::from_millis(10));
    }
    rt.switch(&current, "1.0.99");
    assert_eq!(
        first,
        pid(&rt),
        "wrong handshake must preserve working engine"
    );
    rt.switch(&next, "1.0.99");
    let second = pid(&rt);
    let worker = rt.remote.as_ref().unwrap();
    assert!(worker
        .pipe
        .receive(worker.last.seq.wrapping_add(1))
        .is_err());
    assert_ne!(first, second);
    assert_eq!(rt.version(), "1.0.99");
    for vk in [83, 85, 51, 67, 76, 51] {
        assert_eq!(press(&mut rt, vk), None);
    }
    assert_eq!(rt.preedit().unwrap().text, "妳好");
    rt.clear();
    rt.change_memory(|dir| juling_engine::save_memory(dir, false))
        .unwrap();
    assert!(!rt.memory_enabled());
    rt.change_memory(juling_engine::clear_memory).unwrap();
    rt.change_memory(|dir| juling_engine::save_memory(dir, true))
        .unwrap();
    assert!(rt.memory_enabled());
    for vk in [83, 85, 51, 67, 76, 51] {
        assert_eq!(press(&mut rt, vk), None);
    }
    assert_eq!(rt.preedit().unwrap().text, "你好");
    rt.clear();
    println!("選字記憶跨引擎套用與清除成功");
    for (horizontal, forward, back) in [(true, 40, 38), (false, 39, 37)] {
        juling_engine::save_horizontal(&dir, horizontal).unwrap();
        rt.refresh_mode();
        for vk in [85, 52, 40] {
            assert_eq!(press(&mut rt, vk), None);
        }
        let preedit = rt.preedit();
        let single = size(&mut rt, second);
        press(&mut rt, forward);
        let grid = size(&mut rt, second);
        println!("ㄧˋ horizontal={horizontal} single {single:?}, expanded {grid:?}");
        if horizontal {
            assert!(grid.1 > single.1 && grid.0 > grid.1);
        } else {
            assert!(grid.0 > single.0 && grid.1 <= single.1 * 2);
        }
        assert_eq!(rt.preedit(), preedit);
        press(&mut rt, back);
        assert_eq!(size(&mut rt, second), single);
        press(&mut rt, 9);
        assert_eq!(size(&mut rt, second), grid);
        for vk in [forward, forward, forward, back] {
            press(&mut rt, vk);
        }
        assert_eq!(size(&mut rt, second), grid);
        press(&mut rt, 49);
        assert_eq!(rt.preedit().unwrap().text, "逸");
        rt.clear();
    }
    rt.switch(&current, BUILD);
    assert_eq!(pid(&rt), second);
    rt.change(Engine::toggle_width);
    assert!(!rt.full_width());
    rt.change(Engine::toggle);
    assert!(rt.simplified());
    for v in [53, 74, 191, 32, 69, 74, 73, 54] {
        press(&mut rt, v);
    }
    assert_eq!(press(&mut rt, 13).as_deref(), Some("中国"));
    for v in [186, 186, 72, 73] {
        press(&mut rt, v);
    }
    assert_eq!(press(&mut rt, 13).as_deref(), Some("第一行\n第二行"));
    std::fs::write(dir.join("phrases.txt"), "").unwrap();
    assert!(rt.press(186, false, true).unwrap().is_none());
    assert!(rt.active() && rt.can_switch_language());
    assert!(rt.commit_for_shift().unwrap().is_none());
    assert!(!rt.active());
    assert_eq!(pid(&rt), second);
    press(&mut rt, 53);
    rt.show(&popup, Some(POINT { x: 20, y: 20 }), false)
        .unwrap();
    assert!(desktop.has_candidate(second));
    rt.clear();
    assert!(!desktop.has_candidate(second));
    assert!(!rt.active());
    press(&mut rt, 53);
    unsafe {
        TerminateProcess(rt.remote.as_ref().unwrap().process.0, 1).unwrap();
    }
    assert!(rt.press(74, false, false).is_err());
    assert!(rt.remote.is_none() && !rt.active());
    for v in [53, 74, 191, 32, 69, 74, 73, 54] {
        press(&mut rt, v);
    }
    assert_eq!(press(&mut rt, 13).as_deref(), Some("中国"));
    println!(
        "{}-bit host {} kept alive, worker {first} -> {second}, commit and fallback OK",
        usize::BITS,
        std::process::id()
    );
    drop(rt);
    for name in [
        "phrases.txt",
        "width.txt",
        "mode.txt",
        "mixed-input.txt",
        "horizontal.txt",
        "selection-memory.txt",
        ".selection-memory.lock",
    ] {
        std::fs::remove_file(dir.join(name)).unwrap();
    }
    std::fs::remove_dir(&dir).unwrap();
    std::fs::remove_dir(root.join("PIME")).unwrap();
    std::fs::remove_dir(root).unwrap();
}
