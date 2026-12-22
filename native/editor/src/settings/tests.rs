//! 使用隱藏視窗與假動作，不碰使用者設定、網路、鍵盤與滑鼠。

use super::*;
use std::{
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
        Mutex, MutexGuard, OnceLock,
    },
    time::{Duration, Instant},
};

use crate::WINDOW_TESTS as SERIAL;
static FAIL: AtomicBool = AtomicBool::new(false);
static PANIC: AtomicBool = AtomicBool::new(false);
/// 擋住背景動作，模擬很慢的網路。
static HOLD: AtomicBool = AtomicBool::new(false);
static CHANGED: AtomicBool = AtomicBool::new(false);
static CALLS: AtomicUsize = AtomicUsize::new(0);
static SAVED: Mutex<Vec<(&str, bool)>> = Mutex::new(Vec::new());
static REPORT: Mutex<String> = Mutex::new(String::new());

fn work() -> std::result::Result<(), String> {
    CALLS.fetch_add(1, SeqCst);
    while HOLD.load(SeqCst) {
        std::thread::sleep(Duration::from_millis(2));
    }
    if PANIC.load(SeqCst) {
        std::panic::resume_unwind(Box::new("測試"));
    }
    match FAIL.load(SeqCst) {
        true => Err("檔案正被其他程式使用".into()),
        false => Ok(()),
    }
}

fn save(name: &'static str, value: bool) -> std::result::Result<(), String> {
    SAVED.lock().unwrap().push((name, value));
    work()
}

fn model() -> Model {
    Model {
        reload: || {
            if !CHANGED.load(SeqCst) {
                return Err("測試未變更檔案".to_owned());
            }
            Ok(crate::preferences::Preferences {
                simplified: true,
                full_width: true,
                auto_select: false,
            })
        },
        simplified: false,
        full_width: false,
        auto_select: true,
        version: "0.5.0".into(),
        source_version: Some("0.4.1".into()),
        save_simplified: |value| save("simplified", value),
        save_full_width: |value| save("full", value),
        save_auto_select: |value| save("auto", value),
        open_library: work,
        diagnose: || work().map(|_| REPORT.lock().unwrap().clone()),
        check_update: || work().map(|_| "已經是最新版本。".into()),
    }
}

/// 話術庫的測試同時在別的執行緒開視窗，留在同一個桌面會互搶焦點；這個桌面不會出現在螢幕上。
fn use_private_desktop() {
    windows::core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const c_void, flags: u32, access: u32, security: *const c_void) -> HANDLE);
    windows::core::link!("user32.dll" "system" fn SetThreadDesktop(desktop: HANDLE) -> BOOL);
    const GENERIC_ALL: u32 = 0x1000_0000;
    static DESKTOP: OnceLock<isize> = OnceLock::new();
    let desktop = *DESKTOP.get_or_init(|| unsafe {
        let none = std::ptr::null();
        let name = HSTRING::from(format!("JuLingSettingsTest-{}", std::process::id()));
        let name = PCWSTR(name.as_ptr());
        CreateDesktopW(name, PCWSTR::null(), none, 0, GENERIC_ALL, none).0 as isize
    });
    assert!(unsafe { SetThreadDesktop(HANDLE(desktop as *mut c_void)) }.as_bool());
}

struct Bench {
    app: Rc<App>,
    _guard: MutexGuard<'static, ()>,
}

fn bench() -> Bench {
    bench_with(model())
}

pub(crate) fn change_preferences(real: Model) {
    let b = bench_with(real);
    assert!(!unsafe { IsWindowVisible(b.hwnd.get()) }.as_bool());
    b.click(ACTION);
    b.click(ACTION + 1);
    b.go(Page::Candidates);
    b.click(ACTION);
    b.settle();
    b.go(Page::General);
    send(b.hwnd.get(), WM_ACTIVATE, WA_ACTIVE as usize, 0);
    assert_eq!(b.text(ACTION), "輸出簡體字，開啟");
    assert_eq!(b.text(ACTION + 1), "標點符號，半形");
    assert!(!b.is_on(Task::AutoSelect));
}

fn bench_with(model: Model) -> Bench {
    let guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    for flag in [&FAIL, &PANIC, &HOLD, &CHANGED] {
        flag.store(false, SeqCst);
    }
    CALLS.store(0, SeqCst);
    SAVED.lock().unwrap().clear();
    *REPORT.lock().unwrap() = "chrome.exe　0.4.1\nLINE.exe　0.3.2".into();
    let app = Rc::new(App::new(model));
    app.create(POINT::default()).unwrap();
    let bench = Bench { app, _guard: guard };
    bench.resize(START_SIZE, 96);
    bench
}

impl std::ops::Deref for Bench {
    type Target = App;
    fn deref(&self) -> &App {
        &self.app
    }
}

impl Bench {
    fn resize(&self, (width, height): (i32, i32), dpi: i32) {
        let frame = outer_size((0, 0), unsafe { GetDpiForWindow(self.hwnd.get()) });
        unsafe {
            SetWindowPos(
                self.hwnd.get(),
                None,
                0,
                0,
                dp(width, dpi) + frame.cx,
                dp(height, dpi) + frame.cy,
                // 無螢幕的 CI 可能只有 1024×768，不讓桌面把離屏測試視窗縮小。
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSENDCHANGING,
            )
            .unwrap();
            let mut actual = RECT::default();
            GetWindowRect(self.hwnd.get(), &mut actual).unwrap();
            assert_eq!(
                (actual.right - actual.left, actual.bottom - actual.top),
                (dp(width, dpi) + frame.cx, dp(height, dpi) + frame.cy)
            );
        }
        let palette = self.theme().palette;
        self.restyle(palette, dpi);
    }

    fn shown(&self, id: i32) -> bool {
        let style = unsafe { GetWindowLongPtrW(self.item(id), GWL_STYLE) } as u32;
        style & WS_VISIBLE.0 != 0
    }

    fn click(&self, id: i32) {
        assert!(self.shown(id), "按鈕 {id} 應該看得到");
        // BM_CLICK 在視窗不是作用中時會被略過，其他測試開視窗就會搶走。
        let (notice, button) = ((BN_CLICKED << 16) as usize | id as usize, self.item(id));
        send(self.hwnd.get(), WM_COMMAND, notice, button.0 as isize);
    }

    fn go(&self, page: Page) {
        self.click(NAV + page as i32);
    }

    /// 處理背景送回的訊息，直到全部做完。
    fn settle(&self) {
        let start = Instant::now();
        while self.busy.get().contains(&true) {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "背景動作沒有結束"
            );
            let mut msg = MSG::default();
            while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                unsafe { DispatchMessageW(&msg) };
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn focused(&self) -> i32 {
        unsafe { GetDlgCtrlID(GetFocus()) }
    }

    fn render(&self) -> (i32, i32, Vec<u32>) {
        let layout = self.layout.borrow().clone();
        let mut canvas = Canvas::new(layout.client.right, layout.client.bottom).unwrap();
        self.paint(canvas.dc());
        for (id, area) in layout.controls {
            unsafe {
                let saved = SaveDC(canvas.dc());
                let _ = SetViewportOrgEx(canvas.dc(), area.left, area.top, None);
                let (width, height) = (area.right - area.left, area.bottom - area.top);
                IntersectClipRect(canvas.dc(), 0, 0, width, height);
                let flags = PRF_CLIENT | PRF_NONCLIENT | PRF_ERASEBKGND;
                let dc = canvas.dc().0 as usize;
                send(self.item(id), WM_PRINT, dc, flags as isize);
                let _ = RestoreDC(canvas.dc(), saved);
            }
        }
        let pixels = canvas.pixels().iter().map(|p| p & 0xff_ffff).collect();
        (layout.client.right, layout.client.bottom, pixels)
    }
}

#[test]
fn opens_hidden_on_general_with_the_current_state() {
    let b = bench();
    assert!(!unsafe { IsWindowVisible(b.hwnd.get()) }.as_bool());
    assert_eq!(b.text(HEADING), "一般");
    assert_eq!(b.text(ACTION), "輸出簡體字，關閉");
    assert_eq!(b.text(ACTION + 1), "標點符號，半形");
    assert_eq!(b.text(KEY + 1), "Ctrl + Shift + G");
    assert_eq!(b.text(KEY + 2), "Shift + 空白鍵");
    assert!(b.shown(KEY) && !b.shown(RESULT) && !b.shown(STATUS) && !b.shown(SOURCE));
    b.go(Page::Candidates);
    assert_eq!(b.text(ACTION), "自動選字，開啟");
    assert!(!b.shown(KEY) && !b.shown(SECTION) && !b.shown(ACTION + 1));
    assert_eq!(CALLS.load(SeqCst), 0);
}

#[test]
fn reactivation_picks_up_keyboard_changes_without_writing_them_back() {
    let b = bench();
    assert!(!b.is_on(Task::FullWidth));
    CHANGED.store(true, SeqCst);
    send(b.hwnd.get(), WM_ACTIVATE, WA_ACTIVE as usize, 0);
    assert_eq!(b.text(ACTION + 1), "標點符號，全形");
    assert!(b.is_on(Task::Simplified));
    assert!(!b.is_on(Task::AutoSelect));
    assert_eq!(CALLS.load(SeqCst), 0);
}

#[test]
fn toggles_save_at_once_and_return_to_the_old_value_on_failure() {
    let b = bench();
    for (task, button, name, old) in [
        (Task::Simplified, ACTION, "simplified", false),
        (Task::FullWidth, ACTION + 1, "full", false),
        (Task::AutoSelect, ACTION, "auto", true),
    ] {
        let page = task.page();
        b.go(page);
        b.click(button);
        assert_eq!(b.is_on(task), !old);
        b.settle();
        assert_eq!(SAVED.lock().unwrap().pop(), Some((name, !old)));
        assert_eq!((b.is_on(task), b.note(page)), (!old, Note::Saved));
        assert!(b.shown(STATUS));

        FAIL.store(true, SeqCst);
        b.click(button);
        b.settle();
        assert_eq!(SAVED.lock().unwrap().pop(), Some((name, old)));
        assert_eq!(b.is_on(task), !old);
        assert!(b.text(STATUS).contains("已改回原本的設定"));
        assert!(b.text(STATUS).contains("檔案正被其他程式使用"));
        FAIL.store(false, SeqCst);
    }
    assert_eq!(b.on.get()[..3], [true, true, false]);
}

#[test]
fn slow_work_keeps_the_window_usable_and_runs_only_once() {
    let b = bench();
    HOLD.store(true, SeqCst);
    for (task, waiting) in [
        (Task::Simplified, "輸出簡體字，開啟"),
        (Task::Library, "正在開啟…"),
        (Task::Update, "檢查中…"),
    ] {
        let before = b.writes.borrow().len();
        b.go(task.page());
        for _ in 0..3 {
            b.click(ACTION);
        }
        assert_eq!(b.text(ACTION), waiting);
        assert!(b.is_busy(task));
        let saved = (task != Task::Update) as usize;
        assert_eq!(b.writes.borrow().len(), before + saved);
    }
    b.go(Page::Candidates);
    assert_eq!(b.text(HEADING), "選字");
    HOLD.store(false, SeqCst);
    b.settle();
    assert_eq!(CALLS.load(SeqCst), 3);
    b.go(Page::About);
    assert_eq!(b.text(STATUS), "已經是最新版本。");
    assert_eq!(b.text(ACTION), "檢查更新");
}

#[test]
fn diagnosis_lists_on_first_visit_refreshes_and_recovers() {
    let b = bench();
    HOLD.store(true, SeqCst);
    b.go(Page::Diagnose);
    assert_eq!(b.text(RESULT), "正在檢查，請稍候。");
    HOLD.store(false, SeqCst);
    b.settle();
    assert_eq!(b.text(RESULT), "chrome.exe　0.4.1\r\nLINE.exe　0.3.2");
    b.go(Page::General);
    b.go(Page::Diagnose);
    assert_eq!(CALLS.load(SeqCst), 1);

    FAIL.store(true, SeqCst);
    b.click(ACTION);
    b.settle();
    assert!(b.text(STATUS).contains("沒有檢查成功") && !b.shown(RESULT));

    FAIL.store(false, SeqCst);
    REPORT.lock().unwrap().clear();
    b.click(ACTION);
    b.settle();
    assert_eq!(b.text(RESULT), "沒有發現還在使用舊版的程式，不用處理。");
    assert_eq!((CALLS.load(SeqCst), b.text(STATUS).as_str()), (3, ""));
    assert!(!b.shown(STATUS));
}

#[test]
fn a_crashing_action_never_leaves_the_button_stuck() {
    let b = bench();
    b.go(Page::About);
    PANIC.store(true, SeqCst);
    b.click(ACTION);
    b.settle();
    assert!(matches!(b.note(Page::About), Note::Failed(_)));
    PANIC.store(false, SeqCst);
    b.click(ACTION);
    b.settle();
    assert_eq!(b.note(Page::About), Note::Info("已經是最新版本。".into()));
}

#[test]
fn closing_during_work_is_safe() {
    let b = bench();
    HOLD.store(true, SeqCst);
    b.click(ACTION);
    b.go(Page::About);
    b.click(ACTION);
    send(b.hwnd.get(), WM_CLOSE, 0, 0);
    assert!(b.hwnd.get().is_invalid());
    HOLD.store(false, SeqCst);
    for worker in b.writes.take() {
        worker.join().unwrap();
    }
    assert_eq!(SAVED.lock().unwrap().as_slice(), [("simplified", true)]);
}

#[test]
fn about_explains_only_a_different_version() {
    let b = bench();
    b.go(Page::About);
    assert_eq!(b.text(TITLE), "句翎注音 0.5.0");
    assert!(b.shown(SOURCE) && b.text(SOURCE).contains("0.4.1"));
    for source in [None, Some("0.5.0".to_owned())] {
        b.update(&State {
            simplified: false,
            full_width: false,
            auto_select: true,
            source,
        });
        assert!(!b.shown(SOURCE));
    }
}

#[test]
fn opening_again_refreshes_the_existing_window() {
    let b = bench();
    let deliver = |kind: usize, bytes: &[u8]| {
        let data = CopyData {
            kind,
            size: bytes.len() as u32,
            data: bytes.as_ptr().cast(),
        };
        send(b.hwnd.get(), WM_COPYDATA, 0, &raw const data as isize)
    };
    let state = State {
        simplified: true,
        full_width: true,
        auto_select: false,
        source: Some("0.4.0".into()),
    };
    assert_eq!(deliver(State::KIND, &state.bytes()), 1);
    assert_eq!(b.on.get()[..3], [true, true, false]);
    assert_eq!(b.text(ACTION + 1), "標點符號，全形");
    assert_eq!(b.source.borrow().as_deref(), Some("0.4.0"));
    assert_eq!(CALLS.load(SeqCst), 0);
    for (kind, bytes) in [
        (1, state.bytes()),
        (State::KIND, vec![0, 0]),
        (State::KIND, vec![b'9'; 36]),
        (State::KIND, "000請點這裡".into()),
    ] {
        assert_eq!(deliver(kind, &bytes), 0);
    }
    assert_eq!(b.on.get()[..3], [true, true, false]);
}

#[test]
fn everything_works_from_the_keyboard() {
    use_private_desktop();
    let b = bench();
    let press = |key| assert!(b.key(key, false, false));
    assert_eq!(b.focused(), NAV);
    press(VK_TAB);
    assert_eq!(b.focused(), ACTION);
    press(VK_TAB);
    assert_eq!(b.focused(), ACTION + 1);
    press(VK_RETURN);
    b.settle();
    assert!(b.is_on(Task::FullWidth) && !b.is_on(Task::Simplified));
    press(VK_TAB);
    assert_eq!(b.focused(), NAV);
    press(VK_UP);
    assert_eq!(b.page.get(), Page::General);
    press(VK_DOWN);
    assert_eq!((b.page.get(), b.focused()), (Page::Candidates, NAV + 1));
    press(VK_TAB);
    press(VK_RETURN);
    b.settle();
    assert!(!b.is_on(Task::AutoSelect));
    assert_eq!(b.focused(), ACTION);
    assert!(b.key(VK_TAB, false, true));
    assert_eq!(b.focused(), NAV + 1);
    press(VK_END);
    assert_eq!(b.page.get(), Page::About);
    press(VK_UP);
    b.settle();
    press(VK_TAB);
    press(VK_TAB);
    assert_eq!(b.focused(), RESULT);
    assert!(b.key(VK_A, true, false));
    // 檢查失敗時清單收起來，焦點要回到看得到的按鈕。
    FAIL.store(true, SeqCst);
    b.act(Task::Diagnose);
    b.settle();
    assert_eq!(b.focused(), ACTION);
}

#[test]
fn a_short_window_scrolls_to_everything() {
    let b = bench();
    assert_eq!(b.scroll.get(), 0);
    let bar = || unsafe { GetWindowLongPtrW(b.hwnd.get(), GWL_STYLE) } as u32 & WS_VSCROLL.0 != 0;
    assert!(!bar(), "預設大小不該需要捲動");
    b.resize((560, 360), 144);
    assert!(bar());
    let last = KEY + SHORTCUTS.len() as i32 - 1;
    let bottom = b.client().bottom;
    let nav = b.layout.borrow().find(NAV);
    assert!(b.layout.borrow().find(last).unwrap().bottom > bottom);
    let down = (-20 * WHEEL_DELTA as i32) as u16 as usize;
    send(b.hwnd.get(), WM_MOUSEWHEEL, down << 16, 0);
    let end = b.scroll.get();
    assert!(end > 0 && b.layout.borrow().find(last).unwrap().bottom <= bottom);
    assert_eq!(b.layout.borrow().find(NAV), nav);
    b.scroll_by(9999);
    assert_eq!(b.scroll.get(), end);
    assert!(b.layout.borrow().find(ACTION).unwrap().top < 0);
    b.reveal(ACTION);
    assert!(b.layout.borrow().find(ACTION).unwrap().top >= 0);
    b.scroll_by(50);
    b.go(Page::Candidates);
    assert_eq!(b.scroll.get(), 0);
}

#[test]
fn text_fits_without_overlap_at_every_size() {
    let b = bench();
    let check = |name: &str| {
        let layout = b.layout.borrow().clone();
        let theme = b.theme();
        for (i, (id, a)) in layout.controls.iter().enumerate() {
            assert!(
                a.right > a.left
                    && a.right <= layout.client.right
                    && a.bottom <= layout.height.max(layout.client.bottom),
                "{name} {id} {a:?}"
            );
            for (other, c) in &layout.controls[i + 1..] {
                let apart = a.right <= c.left
                    || c.right <= a.left
                    || a.bottom <= c.top
                    || c.bottom <= a.top;
                assert!(apart, "{name} {id} {a:?} 與 {other} {c:?} 重疊");
            }
            let (width, height) = (a.right - a.left, a.bottom - a.top);
            if let Some(task) = b.task_at(*id) {
                let text = measure(&theme.strong, b.action_text(task), 0).cx;
                assert!(text < width, "{name} 按鈕 {id} 文字被截");
                continue;
            }
            let font = match *id {
                HEADING => &theme.heading,
                SECTION => &theme.strong,
                STATUS | SOURCE => &theme.body,
                id if in_slot(id, TITLE) => &theme.strong,
                id if in_slot(id, HINT) => &theme.small,
                id if (KEY_LABEL..KEY).contains(&id) => &theme.body,
                _ => continue,
            };
            let need = measure(font, &b.text(*id), width).cy;
            assert!(need <= height, "{name} {id} 文字被截：{need} > {height}");
        }
    };
    for size in [MIN_SIZE, START_SIZE, (1600, 900)] {
        for dpi in [96, 120, 144, 192] {
            b.resize(size, dpi);
            for fail in [false, true] {
                FAIL.store(fail, SeqCst);
                for page in Page::ALL {
                    b.go(page);
                    check(&format!("{size:?}@{dpi} {page:?}"));
                    b.click(ACTION);
                    b.settle();
                    check(&format!("{size:?}@{dpi} {page:?} 失敗={fail}"));
                }
            }
        }
    }
}

#[test]
fn colors_stay_readable_where_this_window_adds_new_pairs() {
    let light = |color: u32| {
        let part = |shift: u32| {
            let value = (color >> shift & 0xff) as f64 / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0) + 0.05
    };
    for p in [paint::LIGHT, paint::DARK] {
        for (ink, back, least) in [
            (p.text, p.field, 4.5),
            (p.edge, p.field, 3.0),
            (p.accent, p.row_hot, 3.0),
            (p.muted, p.field, 4.5),
            (p.muted, p.back, 4.5),
            (p.danger, p.back, 4.5),
            (p.ok, p.back, 4.5),
            (p.text, p.ask, 4.5),
        ] {
            let (a, b) = (light(ink), light(back));
            let ratio = a.max(b) / a.min(b);
            assert!(ratio >= least, "{ink:06x} on {back:06x}: {ratio:.2}");
        }
    }
}

#[test]
fn repeated_painting_releases_every_gdi_object() {
    windows::core::link!("user32.dll" "system" fn GetGuiResources(process: HANDLE, flags: u32) -> u32);
    let count = || unsafe { GetGuiResources(GetCurrentProcess(), 0) };
    let b = bench();
    b.restyle(paint::DARK, 96);
    b.render();
    let before = count();
    for _ in 0..100 {
        b.render();
        b.restyle(paint::DARK, 96);
    }
    assert!(
        before > 0 && count() <= before + 3,
        "{before} -> {}",
        count()
    );
}

/// 人工看圖用：設 EDITOR_SNAPSHOT_DIR 後加 `--ignored` 執行，輸出 BMP。
#[test]
#[ignore = "writes bitmaps for visual review"]
fn snapshots() {
    let dir = std::path::PathBuf::from(std::env::var_os("EDITOR_SNAPSHOT_DIR").unwrap());
    let b = bench();
    let shoot = |name: &str| {
        let (width, height, pixels) = b.render();
        let mut file = b"BM".to_vec();
        for n in [
            54 + width * height * 4,
            0,
            54,
            40,
            width,
            -height,
            32 << 16 | 1,
        ] {
            file.extend((n as u32).to_le_bytes());
        }
        file.extend([0; 24]);
        for pixel in pixels {
            file.extend((pixel | 0xff00_0000).to_le_bytes());
        }
        std::fs::write(dir.join(format!("settings-{name}.bmp")), file).unwrap();
    };
    for (theme, palette) in [
        ("light", paint::LIGHT),
        ("dark", paint::DARK),
        ("contrast", Palette::contrast()),
    ] {
        b.resize(START_SIZE, 96);
        b.restyle(palette, 96);
        for page in Page::ALL {
            b.go(page);
            b.settle();
            shoot(&format!("{theme}-{}", page as i32));
        }
        b.go(Page::General);
        b.click(ACTION + 1);
        b.settle();
        shoot(&format!("{theme}-saved"));
        FAIL.store(true, SeqCst);
        b.click(ACTION);
        b.settle();
        b.resize(MIN_SIZE, 144);
        shoot(&format!("{theme}-failed-small-150"));
        FAIL.store(false, SeqCst);
        HOLD.store(true, SeqCst);
        b.go(Page::About);
        b.click(ACTION);
        shoot(&format!("{theme}-checking-150"));
        HOLD.store(false, SeqCst);
        b.settle();
        b.keyboard.set(true);
        b.set_focus(ACTION);
        shoot(&format!("{theme}-updated-150"));
        b.keyboard.set(false);
        b.set_note(Page::About, Note::Idle);
    }
}
