//! 使用隱藏視窗與隔離的測試資料，不碰剪貼簿、鍵盤、滑鼠與使用者檔案。

use super::*;
use crate::WINDOW_TESTS as SERIAL;
use std::sync::MutexGuard;

#[derive(Default)]
struct Shared {
    entries: RefCell<Vec<Entry>>,
    tags: RefCell<Vec<Tag>>,
    incoming: RefCell<Vec<Entry>>,
    fail: Cell<bool>,
    picked: Cell<bool>,
    writes: Cell<usize>,
    target: RefCell<Option<PathBuf>>,
    exported: RefCell<Vec<(PathBuf, Vec<usize>)>>,
}

struct Fake(Rc<Shared>, Vec<Entry>, Vec<Tag>);

impl Fake {
    fn write(&mut self) -> Outcome<()> {
        if self.0.fail.get() {
            return Err("檔案剛被其他程式改過".into());
        }
        self.2.resize(self.1.len(), Tag::default());
        self.0.writes.set(self.0.writes.get() + 1);
        *self.0.entries.borrow_mut() = self.1.clone();
        *self.0.tags.borrow_mut() = self.2.clone();
        Ok(())
    }
}

impl Store for Fake {
    fn entries(&self) -> &[Entry] {
        &self.1
    }
    fn suggest_code(&self) -> String {
        format!("reply-{}", "a".repeat(self.1.len() + 1))
    }
    fn category(&self, index: usize) -> &str {
        &self.2[index].0
    }
    fn starred(&self, index: usize) -> bool {
        self.2[index].1
    }
    fn categories(&self) -> Vec<String> {
        let names: BTreeSet<_> = self.2.iter().map(|tag| tag.0.clone()).collect();
        names.into_iter().filter(|name| !name.is_empty()).collect()
    }
    fn organize(
        &mut self,
        indices: &[usize],
        category: Option<&str>,
        starred: Option<bool>,
    ) -> Outcome<()> {
        for &index in indices.iter().filter(|_| !self.0.fail.get()) {
            assert!(!self.1[index].code.is_empty());
            if let Some(category) = category {
                self.2[index].0 = category.into();
            }
            if let Some(starred) = starred {
                self.2[index].1 = starred;
            }
        }
        self.write()
    }
    fn delete_many(&mut self, indices: &[usize]) -> Outcome<()> {
        for &index in indices.iter().rev().filter(|_| !self.0.fail.get()) {
            self.1.remove(index);
            self.2.remove(index);
        }
        self.write()
    }
    fn save(
        &mut self,
        index: Option<usize>,
        mut entry: Entry,
        category: &str,
        starred: bool,
    ) -> Outcome<usize> {
        if entry.code.is_empty() {
            entry.code = self.suggest_code();
        }
        if self.0.fail.get() {
            return Err("檔案剛被其他程式改過".into());
        }
        let index = index.unwrap_or(self.1.len());
        if index == self.1.len() {
            self.1.push(entry);
        } else {
            self.1[index] = entry;
        }
        self.2.resize(self.1.len(), Tag::default());
        self.2[index] = (category.into(), starred);
        self.write().map(|_| index)
    }
    fn delete(&mut self, index: usize) -> Outcome<()> {
        self.delete_many(&[index])
    }
    fn preview_import(&mut self, _: &Path) -> Outcome<(usize, usize)> {
        let incoming = self.0.incoming.borrow();
        let added = incoming.iter().filter(|e| !self.1.contains(e)).count();
        Ok((added, incoming.len() - added))
    }
    fn apply_import(&mut self) -> Outcome<()> {
        for entry in self.0.incoming.borrow().iter() {
            if !self.1.contains(entry) && !self.0.fail.get() {
                self.1.push(entry.clone());
            }
        }
        self.write()
    }
    fn export(&self, path: &Path, indices: &[usize]) -> Outcome<usize> {
        if self.0.fail.get() {
            return Err("磁碟空間不足".into());
        }
        assert!(!indices.is_empty(), "空清單會變成匯出全部");
        let call = (path.to_owned(), indices.to_vec());
        self.0.exported.borrow_mut().push(call);
        Ok(indices.len())
    }
}

fn entry(code: &str, title: &str, text: &str) -> Entry {
    Entry {
        code: code.into(),
        title: title.into(),
        text: text.into(),
    }
}

fn samples() -> Vec<Entry> {
    vec![
        entry("wait", "請稍候", "您好，請稍候，我幫您確認一下。"),
        entry(
            "refund",
            "退款時間",
            "您好，退款已經送出。\n通常 3 到 5 個工作天會回到原本的付款帳戶。\n\n若超過時間還沒收到，請再跟我們說。",
        ),
        entry("hours", "服務時間", "我們的客服時間是週一到週五，早上九點到下午六點。"),
        entry("thanks", "結束對話", "謝謝您的來訊，祝您有美好的一天！"),
        entry(
            "address-change",
            "修改收件地址需要先確認訂單還沒出貨",
            "可以的，請提供訂單編號和新的收件地址。",
        ),
    ]
}

struct Bench {
    app: Rc<App>,
    disk: Rc<Shared>,
    _guard: MutexGuard<'static, ()>,
}

fn bench(entries: Vec<Entry>) -> Bench {
    let guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let disk = Rc::new(Shared {
        entries: RefCell::new(entries),
        ..Default::default()
    });
    let (opened, picked, target) = (disk.clone(), disk.clone(), disk.clone());
    let app = Rc::new(App::new(
        Box::new(move || {
            if opened.fail.get() {
                return Err("話術檔第 3 行看不懂".into());
            }
            let entries = opened.entries.borrow().clone();
            let mut tags = opened.tags.borrow().clone();
            tags.resize(entries.len(), Tag::default());
            Ok(Box::new(Fake(opened.clone(), entries, tags)) as Box<dyn Store>)
        }),
        Box::new(move |_| picked.picked.get().then(|| "話術.txt".into())),
        Box::new(move |_| target.target.borrow().clone()),
    ));
    app.create(POINT::default()).unwrap();
    let bench = Bench {
        app,
        disk,
        _guard: guard,
    };
    bench.resize(960, 680, 96);
    bench
}

/// 單行 EDIT 在隱藏視窗內不畫文字，所以繪圖測試改在另一個桌面顯示；該桌面不會出現在螢幕上。
fn on_private_desktop(run: impl FnOnce() + Send + 'static) {
    windows::core::link!("user32.dll" "system" fn CreateDesktopW(name: PCWSTR, device: PCWSTR, mode: *const c_void, flags: u32, access: u32, security: *const c_void) -> HANDLE);
    windows::core::link!("user32.dll" "system" fn SetThreadDesktop(desktop: HANDLE) -> BOOL);
    windows::core::link!("user32.dll" "system" fn CloseDesktop(desktop: HANDLE) -> BOOL);
    const GENERIC_ALL: u32 = 0x1000_0000;
    let thread = std::thread::spawn(move || unsafe {
        let none = std::ptr::null();
        let unique = format!("JuLingEditorTest-{:?}", std::thread::current().id());
        let name = HSTRING::from(format!("{unique}-{}", std::process::id()));
        let desktop = CreateDesktopW(
            PCWSTR(name.as_ptr()),
            PCWSTR::null(),
            none,
            0,
            GENERIC_ALL,
            none,
        );
        assert!(!desktop.is_invalid() && SetThreadDesktop(desktop).as_bool());
        run();
        desktop.0 as isize
    });
    let desktop = thread.join().unwrap();
    unsafe {
        let _ = CloseDesktop(HANDLE(desktop as *mut c_void));
    }
}

impl Bench {
    fn show(&self) {
        unsafe {
            let _ = ShowWindow(self.hwnd.get(), SW_SHOWNA);
        }
    }

    fn resize(&self, width: i32, height: i32, dpi: i32) {
        let frame = outer_size(0, 0, unsafe { GetDpiForWindow(self.hwnd.get()) });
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
            GetClientRect(self.hwnd.get(), &mut actual).unwrap();
            assert_eq!(
                (actual.right, actual.bottom),
                (dp(width, dpi), dp(height, dpi))
            );
        }
        let palette = self.theme().palette;
        self.restyle(palette, dpi);
    }

    fn click(&self, id: i32) {
        assert!(self.visible(id), "按鈕 {id} 應該看得到");
        send(self.item(id), BM_CLICK, 0, 0);
    }

    fn enter(&self, id: i32, text: &str) {
        // 多行 EDIT 收到 WM_SETTEXT 不送 EN_CHANGE，用取代選取才跟打字一樣。
        let text = HSTRING::from(text);
        send(self.item(id), EM_SETSEL, 0, -1);
        send(self.item(id), EM_REPLACESEL, 1, text.as_ptr() as isize);
    }

    fn choose(&self, row: usize) {
        let list = self.item(LIST);
        send(list, LB_SETCURSEL, row, 0);
        let notice = LBN_SELCHANGE << 16 | LIST as u32;
        send(
            self.hwnd.get(),
            WM_COMMAND,
            notice as usize,
            list.0 as isize,
        );
    }

    fn focused(&self) -> i32 {
        self.id_of(unsafe { GetFocus() })
    }

    /// 模擬從下拉選單選定一項；控制項本身不會為程式設定的選取送通知。
    fn pick(&self, id: i32, label: &str) {
        let combo = self.item(id);
        let row = (0..send(combo, CB_GETCOUNT, 0, 0))
            .find(|&row| organize::combo_text(combo, row).starts_with(label))
            .unwrap_or_else(|| panic!("下拉選單 {id} 沒有「{label}」"));
        send(combo, CB_SETCURSEL, row as usize, 0);
        let notice = CBN_SELCHANGE << 16 | id as u32;
        send(
            self.hwnd.get(),
            WM_COMMAND,
            notice as usize,
            combo.0 as isize,
        );
    }

    /// 可輸入的下拉選單，字打在它裡面的 EDIT。
    fn type_category(&self, id: i32, text: &str) {
        let edit = unsafe { GetWindow(self.item(id), GW_CHILD) }.unwrap();
        let text = HSTRING::from(text);
        send(edit, EM_SETSEL, 0, -1);
        send(edit, EM_REPLACESEL, 1, text.as_ptr() as isize);
    }

    fn press_list(&self, row: i32, x: i32) {
        let dpi = self.theme().dpi;
        let at = (dp(row * 68 + 30, dpi) << 16 | dp(x, dpi)) as isize;
        for message in [WM_LBUTTONDOWN, WM_LBUTTONUP] {
            let msg = MSG {
                hwnd: self.item(LIST),
                message,
                lParam: LPARAM(at),
                ..Default::default()
            };
            if !self.before(&msg) {
                self.after(&msg);
            }
        }
    }

    fn ticked(&self) -> Vec<usize> {
        self.ticks.borrow().iter().copied().collect()
    }

    fn tags(&self) -> Vec<Tag> {
        self.disk.tags.borrow().clone()
    }

    fn rows(&self) -> isize {
        send(self.item(LIST), LB_GETCOUNT, 0, 0)
    }

    fn stored(&self) -> Vec<Entry> {
        self.disk.entries.borrow().clone()
    }

    fn close(&self) {
        send(self.hwnd.get(), WM_CLOSE, 0, 0);
    }

    fn render(&self) -> (i32, i32, Vec<u32>) {
        let client = self.layout.get().client;
        let mut canvas = Canvas::new(client.right, client.bottom).unwrap();
        self.paint(canvas.dc());
        for (id, area) in self.layout.get().controls() {
            let Some(area) = area.filter(|a| a.right > a.left) else {
                continue;
            };
            let flags = PRF_CLIENT | PRF_NONCLIENT | PRF_ERASEBKGND | PRF_CHILDREN;
            unsafe {
                let saved = SaveDC(canvas.dc());
                let _ = SetViewportOrgEx(canvas.dc(), area.left, area.top, None);
                IntersectClipRect(
                    canvas.dc(),
                    0,
                    0,
                    area.right - area.left,
                    area.bottom - area.top,
                );
                send(
                    self.item(id),
                    WM_PRINT,
                    canvas.dc().0 as usize,
                    flags as isize,
                );
                let _ = RestoreDC(canvas.dc(), saved);
            }
        }
        let pixels = canvas.pixels().iter().map(|p| p & 0xff_ffff).collect();
        (client.right, client.bottom, pixels)
    }
}

impl std::ops::Deref for Bench {
    type Target = App;
    fn deref(&self) -> &App {
        &self.app
    }
}

#[test]
fn window_stays_hidden_and_opens_the_first_phrase() {
    let b = bench(samples());
    let mut class = [0u16; 128];
    let size = unsafe { GetClassNameW(b.hwnd.get(), &mut class) } as usize;
    let name = String::from_utf16_lossy(&class[..size]);
    assert_eq!(
        name,
        format!("JuLingPhraseLibrary-{}", env!("CARGO_PKG_VERSION"))
    );
    assert!(!unsafe { IsWindowVisible(b.hwnd.get()) }.as_bool());
    assert_eq!(b.rows(), 5);
    assert_eq!(b.text(TITLE), "請稍候");
    assert_eq!(b.text(HEADING), "修改話術");
    assert!(!b.dirty());
    assert!(!b.visible(RESET));
}

#[test]
fn an_empty_library_goes_straight_to_a_focused_new_phrase() {
    let b = bench(Vec::new());
    assert_eq!(b.text(HEADING), "新增話術");
    assert_eq!(b.focused(), TITLE);
    assert_eq!(b.text(CODE), "reply-a");
    assert!(!b.dirty() && !b.visible(LIST) && !b.visible(DELETE) && !b.visible(COPY));
    b.enter(TITLE, " 歡迎 ");
    b.enter(BODY, "您好\r\n很高興為您服務");
    assert_eq!(b.text(STATUS), "還沒儲存");
    b.click(SAVE);
    assert_eq!(
        b.stored(),
        [entry("reply-a", "歡迎", "您好\n很高興為您服務")]
    );
    assert_eq!(b.text(STATUS), "✓ 已儲存");
    assert!(b.visible(LIST) && !b.dirty());
}

#[test]
fn title_and_content_are_required_and_code_is_optional() {
    let b = bench(samples());
    b.click(ADD);
    b.click(SAVE);
    assert_eq!(b.missing.get(), (true, true));
    assert_eq!(b.focused(), TITLE);
    assert_eq!(b.text(TITLE_ERROR), "請填標題");
    b.enter(TITLE, "新的");
    assert_eq!(b.missing.get(), (false, true));
    b.enter(BODY, " \r\n ");
    b.click(SAVE);
    assert_eq!((b.focused(), b.stored().len()), (BODY, 5));
    b.enter(BODY, "內容");
    b.enter(CODE, "");
    b.click(SAVE);
    assert_eq!(b.stored()[5], entry("reply-aaaaaa", "新的", "內容"));
    assert_eq!(b.text(CODE), "reply-aaaaaa");
}

#[test]
fn search_covers_title_content_and_code() {
    let b = bench(samples());
    for (query, rows) in [
        ("退款", 1),
        ("工作天", 1),
        ("THANKS", 1),
        ("時間 週一", 1),
        ("您", 3),
    ] {
        b.enter(SEARCH, query);
        assert_eq!(b.rows(), rows, "{query}");
    }
    b.enter(SEARCH, "沒有這個");
    assert!(!b.visible(LIST) && b.visible(CLEAR));
    b.click(CLEAR);
    assert_eq!((b.rows(), b.focused()), (5, SEARCH));
    b.enter(SEARCH, "退款");
    b.choose(0);
    assert_eq!(b.current.get(), Some(1));
    b.enter(TITLE, "改名後搜尋不到");
    b.enter(BODY, "別的內容");
    b.enter(CODE, "other");
    b.click(SAVE);
    assert_eq!((b.rows(), b.text(SEARCH)), (5, String::new()));
}

#[test]
fn switching_never_drops_unsaved_text() {
    let b = bench(samples());
    b.enter(BODY, "改到一半");
    b.choose(2);
    assert_eq!(*b.bar.borrow(), Bar::Ask(After::Select(2)));
    assert_eq!(b.text(BODY), "改到一半");
    assert_eq!(send(b.item(LIST), LB_GETCURSEL, 0, 0), 0);
    b.click(ASK_C);
    assert_eq!((b.text(BODY).as_str(), b.focused()), ("改到一半", BODY));
    b.choose(2);
    b.click(ASK_A);
    assert_eq!(b.stored()[0].text, "改到一半");
    assert_eq!(b.current.get(), Some(2));
    b.enter(TITLE, "不要的修改");
    b.click(ADD);
    b.click(ASK_B);
    assert_eq!(b.stored()[2].title, "服務時間");
    assert_eq!((b.text(TITLE), b.current.get()), (String::new(), None));
}

#[test]
fn a_failed_save_blocks_the_switch_and_keeps_the_text() {
    let b = bench(samples());
    b.enter(BODY, "重要內容");
    b.disk.fail.set(true);
    b.choose(1);
    b.click(ASK_A);
    assert!(matches!(*b.bar.borrow(), Bar::Failed(_)));
    assert_eq!(
        (b.current.get(), b.text(BODY).as_str()),
        (Some(0), "重要內容")
    );
    b.disk.fail.set(false);
    b.disk.entries.borrow_mut()[0].text = "別人改的".into();
    b.click(ASK_B);
    assert_eq!((b.current.get(), b.text(BODY).as_str()), (None, "重要內容"));
    assert!(b.dirty());
    b.click(SAVE);
    assert_eq!(b.stored()[0].text, "別人改的");
    assert_eq!(b.stored()[5].text, "重要內容");
}

#[test]
fn copy_makes_an_unsaved_phrase_with_its_own_code() {
    let b = bench(samples());
    b.choose(1);
    b.click(COPY);
    assert_eq!(b.current.get(), None);
    assert_eq!(b.text(TITLE), "退款時間（複製）");
    assert_eq!(b.text(CODE), "reply-aaaaaa");
    assert!(b.dirty());
    assert_eq!((b.stored().len(), b.focused()), (5, TITLE));
    b.click(SAVE);
    assert_eq!(b.stored()[5].text, samples()[1].text);
}

#[test]
fn delete_needs_confirmation_and_can_empty_the_library() {
    let b = bench(samples()[..2].to_vec());
    b.click(DELETE);
    assert_eq!((b.focused(), b.stored().len()), (ASK_B, 2));
    assert_eq!(b.text(STATUS), "要刪除「請稍候」嗎？刪除前會自動備份。");
    b.click(ASK_B);
    assert_eq!(b.stored().len(), 2);
    b.click(DELETE);
    b.click(ASK_A);
    assert_eq!((b.stored().len(), b.text(TITLE).as_str()), (1, "退款時間"));
    b.click(DELETE);
    b.click(ASK_A);
    assert!(b.stored().is_empty());
    assert_eq!((b.text(HEADING).as_str(), b.focused()), ("新增話術", TITLE));
}

#[test]
fn closing_protects_unsaved_text() {
    let b = bench(samples());
    b.enter(TITLE, "還沒存");
    assert_eq!(send(b.hwnd.get(), WM_QUERYENDSESSION, 0, 0), 0);
    b.close();
    assert_eq!(*b.bar.borrow(), Bar::Ask(After::Close));
    b.click(ASK_C);
    assert!(!b.hwnd.get().is_invalid());
    b.close();
    b.click(ASK_A);
    assert!(b.hwnd.get().is_invalid());
    assert_eq!(b.stored()[0].title, "還沒存");
}

#[test]
fn an_unreadable_file_is_never_written() {
    let b = bench(samples());
    b.disk.fail.set(true);
    b.start();
    assert_eq!(b.text(HEADING), "打不開話術庫");
    assert!(b.text(STATUS).contains("第 3 行"));
    for id in [SAVE, ADD, IMPORT, TITLE, BODY, LIST, SEARCH, DELETE] {
        assert!(!b.visible(id), "{id}");
    }
    assert!(!b.save());
    b.key(VK_S, true, false);
    b.key(VK_N, true, false);
    b.key(VK_ESCAPE, false, false);
    assert_eq!(b.disk.writes.get(), 0);
    assert_eq!(b.focused(), ASK_A);
    b.disk.fail.set(false);
    b.click(ASK_A);
    assert_eq!((b.rows(), b.text(TITLE).as_str()), (5, "請稍候"));
}

#[test]
fn pending_reply_opens_with_a_fresh_code_and_saves_without_retyping() {
    let b = bench(vec![
        entry("hi", "原本", "第一筆"),
        entry("", "第二", "第二筆"),
    ]);
    assert!(b.text(HEADING).contains("待修正"));
    assert!(b.text(STATUS).contains("備份"));
    b.resize(760, 580, 144);
    let layout = b.layout.get();
    let area = layout
        .controls()
        .into_iter()
        .find(|(id, _)| *id == STATUS)
        .unwrap()
        .1
        .unwrap();
    assert!(area.right - area.left >= measure(&b.theme().body, &b.text(STATUS), 0).cx);
    assert_eq!(b.text(TITLE), "第二");
    assert!(!b.text(CODE).is_empty());
    assert!(!b.dirty());
    b.enter(SEARCH, "待修正");
    assert_eq!(b.rows(), 1);
    b.click(SAVE);
    assert_eq!(b.disk.writes.get(), 1);
    assert_eq!(b.stored()[0].code, "hi");
    assert!(!b.stored()[1].code.is_empty());
    assert_eq!(b.text(HEADING), "修改話術");
}

#[test]
fn real_library_round_trip_from_controls_to_ime() {
    let guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!(
        "juling-ui-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&dir).unwrap();
    let root = dir.clone();
    let input = dir.join("incoming.txt");
    std::fs::write(&input, "hi|重複|不要覆蓋\nshipping|寄送|已寄出\\n明天到").unwrap();
    let source = input.clone();
    let shared = dir.join("分享.txt");
    let target = shared.clone();
    let app = Rc::new(App::new(
        Box::new(move || {
            Ok(Box::new(Disk {
                library: Library::open_at(root.clone())?,
                import: None,
            }))
        }),
        Box::new(move |_| Some(source.clone())),
        Box::new(move |_| Some(target.clone())),
    ));
    app.create(POINT::default()).unwrap();
    let b = Bench {
        app,
        disk: Rc::default(),
        _guard: guard,
    };
    assert!(!unsafe { IsWindowVisible(b.hwnd.get()) }.as_bool());
    let read = || Library::open_at(dir.clone()).unwrap();
    let old = read().entries().to_vec();
    b.click(ADD);
    assert!(!b.text(CODE).is_empty());
    let code = "hi";
    b.enter(CODE, code);
    b.enter(TITLE, "進度");
    b.enter(BODY, "收到\r\n正在確認");
    b.click(SAVE);
    assert_eq!(
        read().entries().last(),
        Some(&entry(code, "進度", "收到\n正在確認"))
    );
    b.click(IMPORT);
    assert!(matches!(
        *b.bar.borrow(),
        Bar::Import {
            added: 1,
            skipped: 1
        }
    ));
    b.click(ASK_B);
    assert_eq!(read().entries().len(), old.len() + 1);
    b.click(IMPORT);
    b.click(ASK_A);
    assert_eq!(b.rows(), old.len() as isize + 2);
    assert_eq!(&read().entries()[..old.len()], old.as_slice());
    b.enter(SEARCH, "寄送");
    assert_eq!(b.rows(), 1);
    b.choose(0);
    assert_eq!(b.values().text, "已寄出\n明天到");
    let mut engine = juling_engine::Engine::new(dir.clone());
    for key in [186, 186]
        .into_iter()
        .chain(b"SHIPPING".iter().copied().map(u16::from))
    {
        assert!(engine.press(key, false, false).is_none());
    }
    assert_eq!(
        engine.press(13, false, false).as_deref(),
        Some("已寄出\n明天到")
    );
    b.click(DELETE);
    b.click(ASK_A);
    assert_eq!(read().entries().len(), old.len() + 1);
    b.clear_search();
    b.type_category(CATEGORY, "進度");
    b.click(STAR);
    b.click(SAVE);
    let saved = read();
    let last = saved.entries().len() - 1;
    assert_eq!((saved.category(last), saved.starred(last)), ("進度", true));
    b.click(EXPORT);
    b.click(ASK_A);
    assert_eq!(b.text(STATUS), format!("✓ 已匯出 {} 則", last + 1));
    let file = std::fs::read(&shared).unwrap();
    b.click(EXPORT);
    b.click(ASK_A);
    assert!(b.text(STATUS).contains("已經有「分享.txt」了"));
    assert_eq!(std::fs::read(&shared).unwrap(), file, "同名檔案不覆蓋");
    b.click(ASK_B);
    let friend = dir.join("friend");
    std::fs::create_dir(&friend).unwrap();
    let mut received = Library::open_at(friend).unwrap();
    let plan = received.preview_import(&shared).unwrap();
    received.apply_import(plan).unwrap();
    let got = received.entries().iter().position(|e| e.code == code);
    let got = got.unwrap();
    assert_eq!(received.entries()[got], saved.entries()[last]);
    assert_eq!(
        (received.category(got), received.starred(got)),
        ("進度", false),
        "分類跟著走，星號是個人的"
    );
    b.click(CHECK_ALL);
    b.type_category(MOVE, "舊的");
    b.click(MOVE_GO);
    assert_eq!(read().categories(), ["舊的"]);
    assert!(read().starred(last), "移動分類不影響星號");
    b.click(CHECK_ALL);
    b.click(DELETE_MANY);
    b.click(ASK_A);
    assert!(read().entries().is_empty() && read().categories().is_empty());
    drop(b);
    std::fs::remove_dir_all(dir).unwrap();
}

/// 五則依序：退款＋星號、退款、未分類、出貨、待修正。
fn sorted() -> Bench {
    let mut entries = samples();
    entries[4].code.clear();
    let b = bench(entries);
    let tag = |name: &str, starred| (name.to_owned(), starred);
    *b.disk.tags.borrow_mut() = vec![
        tag("退款", true),
        tag("退款", false),
        tag("", false),
        tag("出貨", false),
        tag("", false),
    ];
    b.start();
    b.open(0);
    b
}

#[test]
fn filters_combine_with_search() {
    let b = sorted();
    for (filter, rows) in [
        ("全部話術（5）", 5),
        ("星號（1）", 1),
        ("未分類（1）", 1),
        ("待修正（1）", 1),
        ("退款（2）", 2),
        ("出貨（1）", 1),
    ] {
        b.pick(FILTER, filter);
        assert_eq!(b.rows(), rows, "{filter}");
    }
    b.pick(FILTER, "退款");
    b.enter(SEARCH, "工作天");
    assert_eq!(*b.view.borrow(), [1]);
    b.enter(SEARCH, "下午六點");
    assert!(b.rows() == 0 && !b.visible(LIST) && !b.visible(CHECK_ALL));
    b.click(SHOW_ALL);
    assert_eq!((b.rows(), b.text(SEARCH)), (5, String::new()));
}

#[test]
fn old_phrases_start_unsorted_and_one_can_be_filed_and_starred() {
    let b = bench(samples());
    assert_eq!(b.text(CATEGORY), "未分類");
    b.pick(FILTER, "未分類（5）");
    b.type_category(CATEGORY, "  招呼 ");
    assert!(b.dirty());
    b.click(STAR);
    b.choose(1);
    assert_eq!(*b.bar.borrow(), Bar::Ask(After::Select(1)));
    b.click(ASK_C);
    b.click(SAVE);
    assert_eq!(b.tags()[0], ("招呼".into(), true));
    assert_eq!(b.text(STATUS), "✓ 已存到「招呼」");
    assert_eq!((b.rows(), b.current.get()), (4, Some(0)), "篩選要留著");
    b.start();
    b.open(0);
    assert_eq!(
        (b.text(CATEGORY).as_str(), b.text(STAR).as_str()),
        ("招呼", "已標星號")
    );
    b.pick(CATEGORY, "未分類");
    b.click(STAR);
    b.click(SAVE);
    assert_eq!(b.tags()[0], Tag::default());
    assert_eq!(*b.filter.borrow(), Filter::Unsorted);
}

#[test]
fn a_new_phrase_joins_the_category_being_viewed() {
    let b = sorted();
    b.pick(FILTER, "退款");
    b.click(ADD);
    assert_eq!(b.text(CATEGORY), "退款");
    assert!(!b.dirty());
    b.enter(TITLE, "新的");
    b.enter(BODY, "內容");
    b.click(SAVE);
    assert_eq!((b.tags()[5].0.as_str(), b.rows()), ("退款", 3));
    b.click(COPY);
    assert_eq!(b.text(CATEGORY), "退款");
}

#[test]
fn bad_category_names_are_explained_and_never_saved() {
    let b = bench(samples());
    for name in ["全部", "常用", "一二三四五六七八九十一二三四五六七"] {
        b.type_category(CATEGORY, name);
        b.click(SAVE);
        assert!(matches!(*b.bar.borrow(), Bar::Notice(_)), "{name}");
        b.click(ASK_A);
        assert_eq!((b.focused(), b.disk.writes.get()), (CATEGORY, 0));
    }
    b.pick(CATEGORY, "輸入新分類");
    b.new_category(CATEGORY);
    assert_eq!((b.text(CATEGORY), b.focused()), (String::new(), CATEGORY));
}

#[test]
fn ticking_rows_moves_stars_and_deletes_only_those() {
    let b = sorted();
    b.press_list(0, 20);
    assert_eq!((b.ticked(), b.current.get()), (vec![0], Some(0)));
    assert!(b.visible(MOVE) && !b.visible(TITLE) && !b.visible(SAVE) && !b.visible(DELETE));
    b.press_list(3, 150);
    assert_eq!(b.ticked(), [0, 3], "勾選中點整列也算");
    assert_eq!(b.text(HEADING), "已勾選 2 則");
    b.click(MOVE_GO);
    assert!(matches!(*b.bar.borrow(), Bar::Notice(_)), "沒選分類不動作");
    b.click(ASK_A);
    b.type_category(MOVE, "常見問題");
    b.click(MOVE_GO);
    assert_eq!(b.text(STATUS), "✓ 2 則已移到「常見問題」");
    assert_eq!(b.tags()[0], ("常見問題".into(), true));
    assert_eq!((b.tags()[3].0.as_str(), b.ticked()), ("常見問題", vec![]));
    assert_eq!((b.text(CATEGORY).as_str(), b.dirty()), ("常見問題", false));
    b.press_list(1, 20);
    b.press_list(2, 20);
    b.click(STAR_ON);
    assert!(b.tags()[1].1 && b.tags()[2].1);
    b.press_list(1, 20);
    b.click(STAR_OFF);
    assert!(!b.tags()[1].1 && b.tags()[2].1);
    b.press_list(0, 20);
    b.pick(MOVE, "未分類");
    b.click(MOVE_GO);
    assert_eq!(b.tags()[0], (String::new(), true));
    b.press_list(0, 20);
    b.press_list(2, 20);
    b.click(DELETE_MANY);
    assert_eq!((b.focused(), b.stored().len()), (ASK_B, 5));
    assert_eq!(
        b.text(STATUS),
        "要刪除「請稍候」「服務時間」，共 2 則話術嗎？刪除前會自動備份。"
    );
    b.click(ASK_B);
    assert_eq!((b.stored().len(), b.ticked()), (5, vec![0, 2]));
    b.click(DELETE_MANY);
    b.click(ASK_A);
    let titles: Vec<_> = b.stored().into_iter().map(|e| e.title).collect();
    assert_eq!(titles[..2], ["退款時間", "結束對話"]);
    assert_eq!(
        (titles.len(), b.text(STATUS).as_str()),
        (3, "✓ 已刪除 2 則")
    );
    assert_eq!(b.text(TITLE), "退款時間");
}

#[test]
fn narrowing_the_list_never_leaves_hidden_ticks() {
    let b = sorted();
    b.click(CHECK_ALL);
    assert_eq!(b.ticked().len(), 5);
    b.click(DELETE_MANY);
    b.enter(SEARCH, "退款");
    assert_eq!(*b.view.borrow(), [1]);
    assert_eq!(b.ticked(), [1]);
    assert!(!b.visible(ASK_A), "條件變了，刪除要重新確認");
    assert_eq!(b.text(STATUS), "4 則看不到了，已取消勾選");
    b.pick(FILTER, "出貨");
    assert!(b.ticked().is_empty() && b.visible(TITLE));
    b.enter(SEARCH, "");
    b.click(CHECK_ALL);
    assert_eq!(b.ticked(), [3], "全選只選目前列出的");
    b.click(DELETE_MANY);
    b.click(ASK_A);
    assert_eq!(b.stored().len(), 4);
    assert_eq!((b.filter.borrow().clone(), b.rows()), (Filter::All, 4));
    b.click(DELETE);
    b.enter(SEARCH, "服務");
    assert_eq!(*b.bar.borrow(), Bar::Idle);
    b.set_focus(LIST);
    b.key(VK_DELETE, false, false);
    assert_eq!(*b.bar.borrow(), Bar::Idle, "左邊沒列出的話術不從清單刪除");
}

#[test]
fn ticking_protects_unsaved_text() {
    let b = bench(samples());
    b.enter(BODY, "改到一半");
    b.press_list(2, 20);
    assert_eq!(*b.bar.borrow(), Bar::Ask(After::Tick(2)));
    assert!(b.ticked().is_empty() && b.visible(BODY));
    b.click(ASK_C);
    assert_eq!(b.text(BODY), "改到一半");
    b.press_list(2, 20);
    b.click(ASK_A);
    assert_eq!(
        (b.stored()[0].text.as_str(), b.ticked()),
        ("改到一半", vec![2])
    );
    b.click(UNTICK);
    assert!(b.visible(BODY) && b.text(BODY) == "改到一半");
    b.enter(BODY, "不要的");
    b.click(CHECK_ALL);
    b.click(ASK_B);
    assert_eq!(b.ticked().len(), 5);
    b.click(CHECK_ALL);
    assert!(b.ticked().is_empty() && !b.dirty());
    assert_eq!(b.text(BODY), "改到一半");
}

#[test]
fn saving_before_select_all_never_widens_the_selection() {
    let b = bench(samples());
    b.enter(SEARCH, "退款");
    b.choose(0);
    b.enter(TITLE, "改名");
    b.enter(BODY, "內容");
    b.enter(CODE, "other");
    b.click(CHECK_ALL);
    b.click(ASK_A);
    assert_eq!((b.rows(), b.ticked()), (5, vec![]));
}

#[test]
fn failed_batches_keep_phrases_and_ticks() {
    let b = sorted();
    b.press_list(0, 20);
    b.press_list(1, 20);
    b.type_category(MOVE, "別的");
    b.disk.fail.set(true);
    b.click(MOVE_GO);
    assert!(matches!(*b.bar.borrow(), Bar::Failed(_)));
    b.click(ASK_A);
    assert_eq!((b.ticked(), b.text(MOVE).as_str()), (vec![0, 1], "別的"));
    b.click(DELETE_MANY);
    b.click(ASK_A);
    assert!(b.text(STATUS).contains("沒有刪除成功"));
    assert_eq!((b.stored().len(), b.ticked()), (5, vec![0, 1]));
    b.disk.fail.set(false);
    b.click(ASK_B);
    assert!(b.ticked().is_empty(), "重新讀取後不沿用舊勾選");
}

#[test]
fn pending_phrases_can_be_deleted_but_not_sorted() {
    let b = sorted();
    b.press_list(3, 20);
    b.press_list(4, 20);
    b.click(STAR_ON);
    assert!(b.text(STATUS).contains("1 則「待修正」"));
    assert_eq!(b.disk.writes.get(), 0);
    b.click(ASK_A);
    b.click(DELETE_MANY);
    b.click(ASK_A);
    assert_eq!(b.stored().len(), 3);
}

#[test]
fn deleting_everything_leads_to_a_new_phrase() {
    let b = bench(samples());
    b.click(CHECK_ALL);
    b.click(DELETE_MANY);
    b.click(ASK_A);
    assert!(b.stored().is_empty());
    assert_eq!((b.text(HEADING).as_str(), b.focused()), ("新增話術", TITLE));
    for id in [FILTER, CHECK_ALL, LIST, SHOW_ALL] {
        assert!(!b.visible(id), "{id}");
    }
    assert!(b.visible(IMPORT) && b.visible(ADD));
}

#[test]
fn batches_work_from_the_keyboard() {
    let b = bench(samples());
    let press = |key| b.key(key, false, false);
    b.set_focus(LIST);
    send(b.item(LIST), LB_SETCURSEL, 1, 0);
    press(VK_SPACE);
    assert_eq!((b.ticked(), b.focused()), (vec![1], LIST));
    b.choose(3);
    assert_eq!(b.ticked(), [1], "方向鍵只移動位置");
    press(VK_SPACE);
    assert_eq!(b.ticked(), [1, 3]);
    let mut seen = Vec::new();
    while b.focused() != SEARCH {
        press(VK_TAB);
        seen.push(b.focused());
        assert!(seen.len() < 20);
    }
    assert_eq!(
        seen,
        [
            MOVE,
            MOVE_GO,
            STAR_ON,
            STAR_OFF,
            DELETE_MANY,
            UNTICK,
            SEARCH
        ]
    );
    b.set_focus(MOVE);
    b.type_category(MOVE, "鍵盤");
    press(VK_RETURN);
    assert_eq!((b.tags()[3].0.as_str(), b.focused()), ("鍵盤", LIST));
    b.key(VK_A, true, false);
    assert_eq!(b.ticked().len(), 5);
    b.key(VK_S, true, false);
    press(VK_DELETE);
    assert_eq!(*b.bar.borrow(), Bar::DeleteMany);
    press(VK_ESCAPE);
    assert_eq!((b.ticked().len(), b.focused()), (5, LIST));
    press(VK_ESCAPE);
    assert!(b.ticked().is_empty() && b.stored().len() == 5);
}

#[test]
fn opened_dropdowns_apply_only_the_chosen_item() {
    on_private_desktop(|| {
        let b = sorted();
        b.show();
        let key = |id: i32, key: VIRTUAL_KEY| {
            b.set_focus(id);
            assert!(!b.dropped(id) || !b.key(key, false, false));
            send(unsafe { GetFocus() }, WM_KEYDOWN, key.0 as usize, 0);
        };
        b.click(CHECK_ALL);
        b.set_focus(FILTER);
        b.key(VK_RETURN, false, false);
        assert!(b.dropped(FILTER));
        send(b.item(FILTER), WM_KEYDOWN, VK_DOWN.0 as usize, 0);
        assert_eq!(b.ticked().len(), 5, "只是路過，還不套用");
        key(FILTER, VK_RETURN);
        assert!(!b.dropped(FILTER));
        assert_eq!(*b.filter.borrow(), Filter::Starred);
        assert_eq!(b.ticked(), [0]);
        b.click(UNTICK);
        b.show_all();

        b.open(3);
        send(b.item(CATEGORY), CB_SHOWDROPDOWN, 1, 0);
        b.set_focus(CATEGORY);
        while b.text(CATEGORY) != "退款" {
            send(unsafe { GetFocus() }, WM_KEYDOWN, VK_DOWN.0 as usize, 0);
        }
        key(CATEGORY, VK_RETURN);
        assert!(!b.dropped(CATEGORY) && b.dirty());
        assert_eq!(b.disk.writes.get(), 0, "展開時的 Enter 只是選定");
        b.key(VK_RETURN, false, false);
        assert_eq!(b.tags()[3].0, "退款");

        b.set_focus(BODY);
        b.open(1);
        let mut range = (0u32, 0u32);
        let edit = unsafe { GetWindow(b.item(CATEGORY), GW_CHILD) }.unwrap();
        send(
            edit,
            EM_GETSEL,
            &raw mut range.0 as usize,
            &raw mut range.1 as isize,
        );
        assert_eq!(range.0, range.1, "沒有焦點時不反白");
    });
}

#[test]
fn ticking_far_down_keeps_the_scroll_position() {
    let many = (0..60)
        .map(|n| {
            entry(
                &format!("c-{}", "a".repeat(n + 1)),
                &format!("第{n}則"),
                "內容",
            )
        })
        .collect();
    let b = bench(many);
    send(b.item(LIST), LB_SETTOPINDEX, 30, 0);
    let top = send(b.item(LIST), LB_GETTOPINDEX, 0, 0);
    b.press_list(1, 20);
    assert_eq!(b.ticked(), [top as usize + 1]);
    assert_eq!(send(b.item(LIST), LB_GETTOPINDEX, 0, 0), top);
}

#[test]
fn import_asks_first_and_reports_the_result() {
    let b = bench(samples());
    b.disk.incoming.borrow_mut().extend([
        samples()[0].clone(),
        entry("new-a", "新的一", "一"),
        entry("new-b", "新的二", "二"),
    ]);
    b.click(IMPORT);
    assert_eq!(*b.bar.borrow(), Bar::Idle, "取消選檔不做事");
    b.disk.picked.set(true);
    b.enter(SEARCH, "退款");
    b.click(IMPORT);
    assert_eq!(
        b.text(STATUS),
        "新增 2 則、略過重複 1 則，原有話術不會被改掉。"
    );
    b.click(ASK_B);
    assert_eq!(b.disk.writes.get(), 0);
    b.click(IMPORT);
    b.click(ASK_A);
    assert_eq!((b.stored().len(), b.rows()), (7, 7));
    assert_eq!(b.text(SEARCH), "");
    assert_eq!(b.text(STATUS), "✓ 已加入 2 則");
    b.click(IMPORT);
    assert!(matches!(*b.bar.borrow(), Bar::Notice(_)));
    b.click(ASK_A);
    assert_eq!(b.disk.writes.get(), 1);
}

#[test]
fn import_protects_the_draft_and_fills_an_empty_library() {
    let b = bench(Vec::new());
    b.disk.picked.set(true);
    b.disk.incoming.borrow_mut().extend(samples());
    b.enter(TITLE, "寫到一半");
    b.click(IMPORT);
    assert_eq!(*b.bar.borrow(), Bar::Ask(After::Import));
    b.click(ASK_B);
    assert!(matches!(*b.bar.borrow(), Bar::Import { added: 5, .. }));
    b.disk.fail.set(true);
    b.click(ASK_A);
    assert!(matches!(*b.bar.borrow(), Bar::Failed(_)));
    b.disk.fail.set(false);
    b.click(IMPORT);
    b.click(ASK_A);
    assert_eq!((b.rows(), b.current.get()), (5, Some(0)));
}

/// 筆數多、有隱藏也有待修正，是說明最長的情況。
fn wide_export(problem: Option<String>) -> Bar {
    Bar::Export(Export {
        indices: (0..120).collect(),
        pending: 30,
        problem,
    })
}

#[test]
fn exporting_everything_counts_hidden_phrases_and_skips_pending_ones() {
    let b = sorted();
    *b.disk.target.borrow_mut() = Some("句翎測試-不存在/全部".into());
    b.pick(FILTER, "退款");
    assert_eq!(b.rows(), 2);
    b.click(EXPORT);
    assert_eq!(
        b.text(STATUS),
        "你沒有勾選，要匯出全部 4 則話術和分類嗎？（包含左邊沒顯示的 2 則）不含星號。\n1 則「待修正」不會匯出。"
    );
    assert!(b.disk.exported.borrow().is_empty(), "確認前不匯出");
    b.click(ASK_B);
    assert_eq!(*b.bar.borrow(), Bar::Idle);
    assert!(b.disk.exported.borrow().is_empty());
    b.click(EXPORT);
    b.click(ASK_A);
    assert_eq!(
        *b.disk.exported.borrow(),
        [("句翎測試-不存在/全部.txt".into(), vec![0, 1, 2, 3])]
    );
    assert_eq!((b.text(STATUS).as_str(), b.rows()), ("✓ 已匯出 4 則", 2));
    assert_eq!(b.disk.writes.get(), 0);
}

#[test]
fn exporting_ticked_phrases_never_widens_to_the_rest() {
    let b = sorted();
    *b.disk.target.borrow_mut() = Some("句翎測試-不存在/勾選.txt".into());
    b.tick(4);
    b.click(EXPORT);
    assert!(matches!(*b.bar.borrow(), Bar::Notice(_)), "只勾了待修正");
    b.click(ASK_A);
    b.tick(1);
    b.tick(3);
    b.click(EXPORT);
    assert_eq!(
        b.text(STATUS),
        "只匯出勾選的 2 則話術和分類，不含星號。\n1 則「待修正」不會匯出。"
    );
    b.enter(SEARCH, "退款");
    assert!(b.disk.exported.borrow().is_empty());
    assert!(
        matches!(*b.bar.borrow(), Bar::Done(_)),
        "勾選變了要重新確認"
    );
    b.click(EXPORT);
    b.click(ASK_A);
    assert_eq!(b.disk.exported.borrow()[0].1, [1]);
    assert_eq!(b.ticked(), [1], "匯出後勾選還在");
}

#[test]
fn exporting_keeps_the_draft_and_retries_after_a_failure() {
    let b = bench(samples());
    b.enter(BODY, "寫到一半");
    b.click(EXPORT);
    assert!(b.text(STATUS).ends_with("還沒儲存的內容不會匯出。"));
    b.click(ASK_A);
    assert_eq!((b.bar.borrow().clone(), b.focused()), (Bar::Idle, EXPORT));
    let taken = std::env::current_exe().unwrap().with_extension("txt");
    std::fs::write(&taken, "原本的內容").unwrap();
    *b.disk.target.borrow_mut() = Some(taken.clone());
    b.click(EXPORT);
    b.click(ASK_A);
    assert!(b.text(STATUS).starts_with("已經有「"));
    assert!(b.disk.exported.borrow().is_empty());
    assert_eq!(std::fs::read_to_string(&taken).unwrap(), "原本的內容");
    std::fs::remove_file(&taken).unwrap();
    b.disk.fail.set(true);
    b.click(ASK_A);
    assert!(b.text(STATUS).contains("磁碟空間不足"));
    b.disk.fail.set(false);
    b.click(ASK_A);
    assert_eq!(b.disk.exported.borrow()[0].1, [0, 1, 2, 3, 4]);
    assert_eq!(b.text(BODY), "寫到一半");
    assert!(b.dirty());
    assert_eq!(b.stored(), samples());
}

#[test]
fn an_empty_library_has_nothing_to_export() {
    let b = bench(Vec::new());
    b.enter(TITLE, "還沒存");
    b.click(EXPORT);
    assert!(matches!(*b.bar.borrow(), Bar::Notice(_)));
    b.click(ASK_A);
    assert_eq!(b.text(TITLE), "還沒存");
}

#[test]
fn everything_works_from_the_keyboard() {
    let b = bench(samples());
    let press = |key| b.key(key, false, false);
    b.set_focus(SEARCH);
    let mut seen = vec![SEARCH];
    loop {
        assert!(press(VK_TAB));
        if b.focused() == SEARCH {
            break;
        }
        seen.push(b.focused());
        assert!(seen.len() < 20);
    }
    assert_eq!(
        seen,
        [
            SEARCH, ADD, IMPORT, EXPORT, FILTER, CHECK_ALL, LIST, TITLE, BODY, CATEGORY, STAR,
            CODE, SAVE, COPY, DELETE
        ]
    );
    b.enter(SEARCH, "服務");
    press(VK_RETURN);
    assert_eq!((b.current.get(), b.focused()), (Some(2), BODY));
    b.enter(BODY, "全天服務");
    b.key(VK_S, true, false);
    assert_eq!(b.stored()[2].text, "全天服務");
    b.key(VK_N, true, false);
    assert_eq!((b.current.get(), b.focused()), (None, TITLE));
    press(VK_RETURN);
    assert_eq!(b.focused(), BODY);
    assert!(!press(VK_RETURN), "內容欄的 Enter 要換行");
    b.set_focus(RESET);
    press(VK_RETURN);
    assert_eq!(b.current.get(), Some(2));
    b.set_focus(LIST);
    press(VK_DELETE);
    press(VK_ESCAPE);
    assert_eq!((b.bar.borrow().clone(), b.stored().len()), (Bar::Idle, 5));
}

#[test]
fn mouse_hover_clicks_and_window_focus() {
    let b = bench(samples());
    let mouse = |id: i32, message: u32, x: i32, y: i32| MSG {
        hwnd: b.item(id),
        message,
        lParam: LPARAM((y << 16 | x) as isize),
        ..Default::default()
    };
    assert!(!b.before(&mouse(ADD, WM_MOUSEMOVE, 5, 5)));
    assert_eq!(b.hot.get(), b.item(ADD));
    b.before(&mouse(LIST, WM_MOUSEMOVE, 20, 80));
    assert_eq!(b.hot_row.get(), 1);
    b.before(&mouse(LIST, WM_MOUSELEAVE, 0, 0));
    assert_eq!((b.hot_row.get(), b.hot.get()), (-1, HWND::default()));
    b.choose(3);
    b.after(&mouse(LIST, WM_LBUTTONUP, 20, 220));
    assert_eq!((b.current.get(), b.focused()), (Some(3), BODY));
    let frame = b.layout.get().title_frame;
    let corner = (frame.top + 3) << 16 | (frame.left + 3);
    send(b.hwnd.get(), WM_LBUTTONDOWN, 0, corner as isize);
    assert_eq!(b.focused(), TITLE);
    b.set_focus(SEARCH);
    send(b.hwnd.get(), WM_SETFOCUS, 0, 0);
    assert_eq!(b.focused(), SEARCH);
    let mut stray = mouse(TITLE, WM_CHAR, 0, 0);
    stray.wParam = WPARAM(0x7f);
    assert!(b.before(&stray));
}

#[test]
fn controls_never_overlap_or_leave_the_window() {
    let b = bench(samples());
    let check = |name: &str| {
        let layout = b.layout.get();
        let areas: Vec<_> = layout
            .controls()
            .into_iter()
            .filter_map(|(id, area)| Some((id, area.filter(|a| a.right > a.left)?)))
            .collect();
        for (i, (id, a)) in areas.iter().enumerate() {
            assert!(
                a.left >= 0
                    && a.top >= 0
                    && a.right <= layout.client.right
                    && a.bottom <= layout.client.bottom,
                "{name} {id} {a:?}"
            );
            for (other, c) in &areas[i + 1..] {
                let apart = a.right <= c.left
                    || c.right <= a.left
                    || a.bottom <= c.top
                    || c.bottom <= a.top;
                assert!(apart, "{name} {id} {a:?} 與 {other} {c:?} 重疊");
            }
        }
        let theme = b.theme();
        for (id, area) in areas {
            if COMBOS.contains(&id) {
                let mut actual = RECT::default();
                unsafe { GetWindowRect(b.item(id), &mut actual) }.unwrap();
                let (actual, planned) = (actual.bottom - actual.top, area.bottom - area.top);
                assert_eq!(actual, planned, "{name} 下拉選單 {id} 的收合高度");
            }
            if BUTTONS.contains(&id) && id != CLEAR {
                let text = measure(&theme.strong, &b.text(id), 0).cx;
                assert!(area.right - area.left >= text, "{name} 按鈕 {id} 文字被截");
            }
        }
    };
    for (width, height) in [(760, 580), (960, 680), (1600, 900)] {
        for dpi in [96, 120, 144, 192] {
            b.resize(width, height, dpi);
            let name = format!("{width}x{height}@{dpi}");
            b.open(0);
            check(&name);
            b.enter(BODY, "改過");
            check(&name);
            for bar in [
                Bar::Ask(After::Add),
                Bar::Ask(After::Reset),
                Bar::Delete,
                Bar::Import {
                    added: 120,
                    skipped: 30,
                },
                wide_export(None),
                wide_export(Some(
                    "沒有匯出成功：磁碟空間不足\n你的話術沒有變動。".into(),
                )),
                Bar::Failed("沒有儲存成功：檔案剛被其他程式改過\n你輸入的內容還在。".into()),
            ] {
                b.set_bar(bar);
                check(&name);
            }
            b.draft(None);
            b.enter(SEARCH, "退款");
            check(&name);
            b.enter(SEARCH, "沒有這個");
            check(&name);
            b.clear_search();
            b.tick_all();
            for bar in [
                Bar::Idle,
                Bar::DeleteMany,
                wide_export(None),
                Bar::Failed("沒有整理成功：檔案剛被其他程式改過\n話術和勾選都還在。".into()),
            ] {
                b.set_bar(bar);
                check(&format!("{name} 整理"));
            }
            b.untick();
        }
    }
}

#[test]
fn text_colors_are_readable_in_both_themes() {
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
            (p.text, p.back, 4.5),
            (p.text, p.pane, 4.5),
            (p.text, p.row_hot, 4.5),
            (p.text, p.ask, 4.5),
            (p.text, p.alert, 4.5),
            (p.muted, p.back, 4.5),
            (p.muted, p.pane, 4.5),
            (p.muted, p.field, 4.5),
            (p.muted, p.row_hot, 4.5),
            (p.on_fill, p.fill, 4.5),
            (p.on_fill, p.fill_hot, 4.5),
            (p.on_row, p.row, 4.5),
            (p.on_row_muted, p.row, 4.5),
            (p.danger, p.back, 4.5),
            (p.back, p.danger, 4.5),
            (p.ok, p.back, 4.5),
            (p.edge, p.back, 3.0),
            (p.accent, p.back, 3.0),
        ] {
            let (a, b) = (light(ink), light(back));
            let ratio = a.max(b) / a.min(b);
            assert!(ratio >= least, "{ink:06x} on {back:06x}: {ratio:.2}");
        }
    }
}

#[test]
fn repeated_painting_releases_every_gdi_object() {
    windows::core::link!("kernel32.dll" "system" fn GetCurrentProcess() -> HANDLE);
    windows::core::link!("user32.dll" "system" fn GetGuiResources(process: HANDLE, flags: u32) -> u32);
    let count = || unsafe { GetGuiResources(GetCurrentProcess(), 0) };
    let b = bench(samples());
    b.restyle(paint::DARK, 96);
    b.render();
    let before = count();
    for _ in 0..30 {
        b.render();
        b.restyle(paint::DARK, 96);
    }
    assert!(
        before > 0 && count() <= before + 3,
        "{before} -> {}",
        count()
    );
}

#[test]
fn every_field_draws_its_text() {
    on_private_desktop(check_every_field);
}

fn check_every_field() {
    let b = bench(samples());
    b.show();
    for dpi in [96, 120, 144, 192] {
        b.resize(960, 680, dpi);
        b.open(1);
        let (width, _, pixels) = b.render();
        let field = b.theme().palette.field;
        for (id, area) in b.layout.get().controls() {
            let Some(area) = area.filter(|_| [TITLE, BODY, CODE].contains(&id)) else {
                continue;
            };
            let ink = (area.top..area.bottom)
                .flat_map(|y| (area.left..area.right).map(move |x| (y * width + x) as usize))
                .filter(|&at| pixels[at] != field)
                .count();
            assert!(ink > 50, "{id} @{dpi}: {ink}");
        }
    }
}

/// 人工看圖用：設 EDITOR_SNAPSHOT_DIR 後加 `--ignored` 執行，輸出 BMP。
#[test]
#[ignore = "writes bitmaps for visual review"]
fn snapshots() {
    on_private_desktop(write_snapshots);
}

fn write_snapshots() {
    let dir = PathBuf::from(std::env::var_os("EDITOR_SNAPSHOT_DIR").unwrap());
    let b = bench(samples());
    let tags = [("退款", true), ("退款", false), ("", false), ("出貨", true)];
    *b.disk.tags.borrow_mut() = tags.map(|(name, star)| (name.into(), star)).to_vec();
    b.start();
    b.show();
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
        std::fs::write(dir.join(format!("{name}.bmp")), file).unwrap();
    };
    for (theme, palette) in [
        ("light", paint::LIGHT),
        ("dark", paint::DARK),
        ("contrast", Palette::contrast()),
    ] {
        b.restyle(palette, 96);
        b.resize(960, 680, 96);
        b.open(1);
        b.set_focus(BODY);
        shoot(&format!("{theme}-edit"));
        b.enter(BODY, &"改過的內容，每行都不一樣。\r\n".repeat(30));
        shoot(&format!("{theme}-dirty-long"));
        b.request(After::Select(0));
        shoot(&format!("{theme}-ask"));
        b.open(1);
        b.set_bar(Bar::Delete);
        shoot(&format!("{theme}-delete"));
        b.set_bar(Bar::Import {
            added: 12,
            skipped: 3,
        });
        shoot(&format!("{theme}-import"));
        b.ask_export();
        shoot(&format!("{theme}-export"));
        b.resize(760, 580, 144);
        shoot(&format!("{theme}-export-small-150"));
        b.resize(960, 680, 96);
        b.draft(None);
        b.save();
        shoot(&format!("{theme}-missing"));
        b.enter(SEARCH, "找不到的字");
        shoot(&format!("{theme}-nothing"));
        b.clear_search();
        b.open(0);
        for index in [0, 1, 3] {
            b.tick(index);
        }
        b.type_category(MOVE, "常見問題");
        shoot(&format!("{theme}-batch"));
        b.set_bar(Bar::DeleteMany);
        shoot(&format!("{theme}-batch-delete"));
        b.resize(760, 580, 144);
        shoot(&format!("{theme}-batch-small-150"));
        b.resize(960, 680, 96);
        b.untick();
        b.pick(FILTER, "退款");
        shoot(&format!("{theme}-filter"));
        b.show_all();
        b.open(0);
        b.set_bar(Bar::Done("✓ 已儲存".into()));
        b.resize(760, 580, 144);
        shoot(&format!("{theme}-small-150"));
    }
    b.resize(960, 680, 96);
    b.restyle(paint::LIGHT, 96);
    b.disk
        .entries
        .borrow_mut()
        .push(entry("", "回覆", "請稍候，我正在確認。"));
    b.start();
    shoot("light-repair");
    b.restyle(paint::DARK, 144);
    b.resize(760, 580, 144);
    shoot("dark-repair-small");
    b.restyle(paint::LIGHT, 96);
    b.resize(960, 680, 96);
    b.disk.entries.borrow_mut().clear();
    b.start();
    shoot("light-empty");
    b.disk.fail.set(true);
    b.start();
    shoot("light-broken");
}
