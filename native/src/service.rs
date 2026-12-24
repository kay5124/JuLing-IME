use super::*;
use crate::bridge::Runtime;
use crate::{
    edit::{self, Target},
    menu::Menu,
    popup::Popup,
};
use juling_engine::Engine;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
};
use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState;

pub(crate) fn caps_lock() -> bool {
    unsafe { GetKeyState(20) & 1 != 0 }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct BarMode {
    pub english: bool,
    pub simplified: bool,
    pub full_width: bool,
}

pub struct State {
    pub(crate) class: GUID,
    secure: Cell<bool>,
    pub(crate) engine: RefCell<Runtime>,
    pub english: Cell<bool>,
    pub popup: Popup,
    pub origin: RefCell<Option<Target>>,
    pub continuation: RefCell<Option<Target>>,
    pub(crate) inline: RefCell<Option<Rc<edit::Inline>>>,
    pub epoch: Cell<u64>,
    pub pending: Cell<Option<Key>>,
    pub queue: RefCell<VecDeque<Key>>,
    pub client: Cell<u32>,
    pub manager: RefCell<Option<ITfThreadMgr>>,
    pub sink: RefCell<Option<ITfLangBarItemSink>>,
    last_icon: Cell<Option<BarMode>>,
    retry_icon: Cell<bool>,
}

impl State {
    pub fn reset(&self) {
        self.end(None);
    }

    /// 離開輸入框時先確認整句，避免未確認的文字消失。
    pub(crate) fn settle(&self) {
        self.end(self.confirm_sentence());
    }

    pub(crate) fn confirm_sentence(&self) -> Option<String> {
        if self.secure.get() || self.inline.borrow().is_none() {
            return None;
        }
        self.engine.try_borrow_mut().ok()?.confirm_sentence()
    }

    fn end(&self, commit: Option<String>) {
        let inline = self.inline.take();
        self.epoch.set(self.epoch.get().wrapping_add(1));
        self.pending.set(None);
        self.queue.borrow_mut().clear();
        self.origin.take();
        self.continuation.take();
        if let Ok(mut e) = self.engine.try_borrow_mut() {
            e.clear();
        }
        self.sync_icon();
        self.popup.hide();
        if let Some(current) = inline {
            current.close(self.client.get(), commit);
        }
    }

    pub(crate) fn bar_mode(&self) -> Result<BarMode> {
        let engine = self.engine.try_borrow().map_err(|_| E_UNEXPECTED)?;
        Ok(BarMode {
            english: self.english.get() || engine.english_segment(),
            simplified: engine.simplified(),
            full_width: engine.full_width(),
        })
    }

    pub(crate) fn sync_icon(&self) {
        if self.last_icon.get() != self.bar_mode().ok() {
            self.update_icon();
        }
    }

    pub fn update_icon(&self) {
        self.notify_icon(true);
    }

    fn notify_icon(&self, allow_retry: bool) {
        self.retry_icon.set(false);
        let sink = self.sink.borrow().clone();
        if let Some(sink) = sink {
            let mode = self.bar_mode().ok();
            self.last_icon.set(mode);
            let flags = TF_LBI_TEXT | TF_LBI_ICON | TF_LBI_TOOLTIP;
            if mode.is_none() || unsafe { sink.OnUpdate(flags) }.is_err() {
                self.retry_icon.set(allow_retry);
            }
        }
        if self.publish_mode().is_err() {
            self.retry_icon.set(allow_retry);
        }
    }

    /// 寫入時會通知其他程式，過程中不能借用任何 RefCell。
    fn publish_mode(&self) -> Result<()> {
        if self.secure.get() {
            return Ok(());
        }
        let manager = self.manager.borrow().clone();
        let Some(manager) = manager else {
            return Ok(());
        };
        crate::mode::publish(&manager, self.client.get(), self.bar_mode()?)
    }

    pub fn change_language(&self) {
        self.continuation.take();
        if let Ok(mut engine) = self.engine.try_borrow_mut() {
            engine.clear();
        }
        self.english.set(!self.english.get());
        self.update_icon();
    }

    fn refresh(&self) {
        if let Ok(mut engine) = self.engine.try_borrow_mut() {
            engine.refresh_mode();
        }
        self.update_icon();
    }

    pub(crate) fn change(&self, toggle: fn(&mut Engine)) {
        let Ok(mut engine) = self.engine.try_borrow_mut() else {
            return;
        };
        engine.change(toggle);
        let inline = self.inline.borrow().is_some();
        let at = self.origin.borrow().as_ref().and_then(|t| t.at);
        let _ = engine.show(&self.popup, at, inline);
        drop(engine);
        self.update_icon();
    }

    pub fn toggle_width(&self) {
        self.change(Engine::toggle_width);
    }
    pub fn toggle(&self) {
        self.change(Engine::toggle);
    }
    pub fn toggle_auto_select(&self) {
        self.change(Engine::toggle_auto_select);
    }

    fn tool_path(&self, name: &str) -> Option<std::path::PathBuf> {
        use std::os::windows::ffi::OsStringExt;
        if self.secure.get() {
            return None;
        }
        if let Some(file) = crate::installed::current_tool(name) {
            return Some(file);
        }
        let file = format!("{name}-{}.exe", env!("CARGO_PKG_VERSION"));
        let editor = unsafe { crate::registration::installed_path(&file) };
        let path = std::path::PathBuf::from(std::ffi::OsString::from_wide(&editor.ok()?));
        path.is_absolute().then_some(path)
    }

    pub fn edit(&self) {
        self.launch("JuLingEditor", &[]);
    }

    pub fn settings(&self) {
        let version = self.engine.borrow().version().to_owned();
        self.launch("JuLingEditor", &["--settings", &version]);
    }

    pub fn check_update(&self) {
        self.launch("JuLingUpdate", &["--interactive"]);
    }

    fn launch(&self, name: &str, args: &[&str]) {
        if self.secure.get() {
            return;
        }
        self.settle();
        let started = self.tool_path(name).and_then(|exe| {
            std::process::Command::new(&exe)
                .args(args)
                .current_dir(exe.parent()?)
                .spawn()
                .ok()
        });
        if started.is_none() {
            self.popup
                .show("無法開啟，請從開始功能表開啟「句翎設定」。", None);
        }
    }
}

#[implement(ITfTextInputProcessorEx, ITfKeyEventSink, ITfThreadMgrEventSink)]
pub struct Tip {
    _life: Lifetime,
    state: Rc<State>,
    menu: RefCell<Option<ITfLangBarItem>>,
    cookie: Cell<Option<u32>>,
    shift: Cell<bool>,
    swallow_up: Cell<Option<u16>>,
}

impl Tip {
    #[cfg(test)]
    pub(crate) fn test_state() -> Rc<State> {
        Tip::new(CLASS).state
    }

    #[cfg(test)]
    pub(crate) fn test_keys(client: u32) -> (ITfKeyEventSink, Rc<State>) {
        let tip = Tip::new(CLASS);
        let state = tip.state.clone();
        state.client.set(client);
        (tip.into(), state)
    }

    pub fn new(class: GUID) -> Self {
        let dir = juling_engine::library::user_dir()
            .unwrap_or_else(|| std::path::PathBuf::from(r"\\.\NUL"));
        Self {
            _life: Lifetime::new(),
            state: Rc::new(State {
                class,
                secure: Cell::default(),
                engine: RefCell::new(Runtime::new(dir)),
                english: Cell::new(false),
                popup: Popup::default(),
                origin: RefCell::default(),
                continuation: RefCell::default(),
                inline: RefCell::default(),
                epoch: Cell::new(0),
                pending: Cell::new(None),
                queue: RefCell::default(),
                client: Cell::new(0),
                manager: RefCell::default(),
                sink: RefCell::default(),
                last_icon: Cell::default(),
                retry_icon: Cell::default(),
            }),
            menu: RefCell::default(),
            cookie: Cell::default(),
            shift: Cell::default(),
            swallow_up: Cell::default(),
        }
    }
}

impl ITfTextInputProcessor_Impl for Tip_Impl {
    fn Activate(&self, tm: Ref<ITfThreadMgr>, id: u32) -> Result<()> {
        let tm = tm.ok()?;
        if self.state.manager.borrow().is_some() {
            return Err(E_UNEXPECTED.into());
        }
        let keymgr: ITfKeystrokeMgr = tm.cast()?;
        let keys: ITfKeyEventSink = self.to_interface();
        let events: ITfThreadMgrEventSink = self.to_interface();
        unsafe {
            keymgr.AdviseKeyEventSink(id, &keys, true)?;
            self.state.client.set(id);
            self.state.manager.replace(Some(tm.clone()));
            if let Ok(src) = tm.cast::<ITfSource>() {
                self.cookie
                    .set(src.AdviseSink(&ITfThreadMgrEventSink::IID, &events).ok());
            }
            if self.state.secure.get() {
                return Ok(());
            }
            if let Ok(bar) = tm.cast::<ITfLangBarItemMgr>() {
                let menu: ITfLangBarItemButton = Menu::new(self.state.clone()).into();
                let item: ITfLangBarItem = menu.cast()?;
                if bar.AddItem(&item).is_ok() {
                    self.menu.replace(Some(item));
                }
            }
        }
        // 啟用時不一定會收到焦點通知，先對外寫一次目前狀態。
        self.state.refresh();
        Ok(())
    }
    fn Deactivate(&self) -> Result<()> {
        self.leave();
        if let Ok(mut engine) = self.state.engine.try_borrow_mut() {
            engine.disconnect();
        }
        self.state.secure.set(false);
        let Some(tm) = self.state.manager.take() else {
            return Ok(());
        };
        unsafe {
            if let (Some(menu), Ok(bar)) = (self.menu.take(), tm.cast::<ITfLangBarItemMgr>()) {
                let _ = bar.RemoveItem(&menu);
            }
            self.state.sink.take();
            if let (Some(cookie), Ok(src)) = (self.cookie.take(), tm.cast::<ITfSource>()) {
                let _ = src.UnadviseSink(cookie);
            }
            tm.cast::<ITfKeystrokeMgr>()?
                .UnadviseKeyEventSink(self.state.client.replace(0))
        }
    }
}

impl ITfTextInputProcessorEx_Impl for Tip_Impl {
    fn ActivateEx(&self, tm: Ref<ITfThreadMgr>, id: u32, flags: u32) -> Result<()> {
        if self.state.manager.borrow().is_some() {
            return Err(E_UNEXPECTED.into());
        }
        self.state.secure.set(flags & TF_TMF_SECUREMODE != 0);
        self.Activate(tm, id)
    }
}

#[derive(Clone, Copy)]
pub struct Key {
    pub vk: u16,
    pub shift: bool,
    pub ctrl: bool,
    other: bool,
}
impl Key {
    #[cfg(test)]
    pub(crate) fn test_plain(vk: u16) -> Self {
        Self {
            vk,
            shift: false,
            ctrl: false,
            other: false,
        }
    }

    fn read(w: WPARAM) -> Self {
        let down = |vk| unsafe { GetKeyState(vk) < 0 };
        Self {
            vk: w.0 as u16,
            shift: down(16),
            ctrl: down(17),
            other: down(18) || down(91) || down(92),
        }
    }
    fn editor(self) -> bool {
        self.ctrl && self.shift && self.vk == 186
    }
    fn toggle(self) -> bool {
        self.ctrl && self.shift && self.vk == 71
    }
    fn width(self) -> bool {
        !self.ctrl && self.shift && self.vk == 32
    }
    fn shortcut(self) -> bool {
        self.toggle() || self.editor() || self.width()
    }
    fn pass_in_english(self) -> bool {
        !self.shift_key() && (self.other || !self.shortcut())
    }
    pub(crate) fn shift_key(self) -> bool {
        matches!(self.vk, 16 | 160 | 161)
    }

    fn leaves_text_alone(self) -> bool {
        matches!(
            self.vk,
            17 | 18 | 0x2C | 0x5B..=0x5D | 0x90 | 0x91 | 162..=165 | 0xA6..=0xB7
        )
    }

    fn waits_for_edit(self, current: Key, queue: &VecDeque<Key>) -> bool {
        if matches!(self.vk, 8 | 9 | 13 | 27 | 32 | 33..=40) {
            return true;
        }
        let previous = queue.back().copied().unwrap_or(current);
        !self.ctrl
            && !self.shift
            && !previous.ctrl
            && !previous.shift
            && juling_engine::is_zhuyin_tone_pair(previous.vk, self.vk)
    }
}

impl Tip_Impl {
    fn idle(&self) -> bool {
        self.state.origin.borrow().is_none()
            && self.state.pending.get().is_none()
            && self.state.inline.borrow().is_none()
    }

    fn field(&self, ctx: Option<&ITfContext>, key: Key, locate: bool) -> Option<edit::Field> {
        if let Some(ctx) = ctx.filter(|_| !self.state.secure.get()) {
            match edit::inspect(ctx, self.state.client.get(), locate) {
                Ok(field) => return Some(field),
                Err(e)
                    if key.shift_key()
                        && self.idle()
                        && matches!(
                            e.code(),
                            TF_E_NOSELECTION | TF_E_LOCKED | TF_E_SYNCHRONOUS | E_NOTIMPL
                        )
                        && !edit::blocked(ctx) =>
                {
                    return Some(edit::Field { at: None });
                }
                Err(e)
                    if matches!(e.code(), TF_E_LOCKED | TF_E_SYNCHRONOUS)
                        && self
                            .state
                            .origin
                            .borrow()
                            .as_ref()
                            .is_some_and(|t| t.matches(ctx)) =>
                {
                    if key.shift_key() || key.shortcut() || key.vk == 20 {
                        self.shift.set(false);
                        return None;
                    }
                    return Some(edit::Field { at: None });
                }
                Err(_) => {}
            }
        }
        self.cancel();
        None
    }

    fn feedback(&self, field: edit::Field, caps_changed: bool) {
        let Ok(mut engine) = self.state.engine.try_borrow_mut() else {
            return;
        };
        let at = field
            .at
            .or_else(|| self.state.origin.borrow().as_ref().and_then(|t| t.at));
        let inline = self.state.inline.borrow().is_some();
        if !engine.active() {
            engine.prepare();
            engine.refresh_mode();
        }
        let _ = engine.feedback(&self.state.popup, at, inline, caps_lock(), caps_changed);
        drop(engine);
        self.state.sync_icon();
    }

    fn track_shift(&self, ctx: Option<&ITfContext>, k: Key, l: LPARAM) -> bool {
        if l.0 & (1 << 30) == 0 {
            let ready = !k.ctrl
                && !k.other
                && !self.state.secure.get()
                && self.state.pending.get().is_none()
                && ctx.is_some_and(|c| !edit::blocked(c))
                && self
                    .state
                    .engine
                    .try_borrow()
                    .is_ok_and(|engine| engine.can_switch_language());
            self.shift.set(ready);
        }
        self.shift.get()
    }

    fn cancel(&self) {
        self.shift.set(false);
        self.swallow_up.set(None);
        self.state.reset();
    }

    fn leave(&self) {
        self.state.settle();
        self.cancel();
    }

    fn pass_key_down(&self, k: Key) -> bool {
        if self.state.retry_icon.get() {
            self.state.notify_icon(false);
        }
        if !self.state.english.get() || !k.pass_in_english() || !self.idle() {
            return false;
        }
        self.shift.set(false);
        if self.swallow_up.get() == Some(k.vk) {
            self.swallow_up.set(None);
        }
        true
    }

    fn interested(&self, ctx: &ITfContext, k: Key) -> bool {
        if self.state.secure.get() || k.other || edit::blocked(ctx) {
            return false;
        }
        if k.shortcut() {
            return true;
        }
        if self.state.english.get() {
            return false;
        }
        if self
            .state
            .pending
            .get()
            .is_some_and(|current| k.waits_for_edit(current, &self.state.queue.borrow()))
        {
            return true;
        }
        self.state
            .engine
            .try_borrow()
            .is_ok_and(|e| e.wants(k.vk, k.shift, k.ctrl))
    }
}

impl ITfKeyEventSink_Impl for Tip_Impl {
    fn OnSetFocus(&self, foreground: BOOL) -> Result<()> {
        if !foreground.as_bool() {
            self.leave()
        } else {
            self.state.refresh();
        }
        Ok(())
    }
    fn OnTestKeyDown(&self, ctx: Ref<ITfContext>, w: WPARAM, l: LPARAM) -> Result<BOOL> {
        let k = Key::read(w);
        if self.pass_key_down(k) || self.field(ctx.as_ref(), k, false).is_none() {
            return Ok(false.into());
        }
        if k.shift_key() {
            return Ok(self.track_shift(ctx.as_ref(), k, l).into());
        }
        self.shift.set(false);
        let Some(ctx) = ctx.as_ref() else {
            self.leave();
            return Ok(false.into());
        };
        let moved = self
            .state
            .origin
            .borrow()
            .as_ref()
            .is_some_and(|old| !old.matches(ctx));
        if moved {
            self.leave();
        }
        if k.vk == 20 {
            return Ok(false.into());
        }
        let wants = self.interested(ctx, k);
        if !wants
            && !k.leaves_text_alone()
            && (self.state.origin.borrow().is_some() || self.state.continuation.borrow().is_some())
        {
            self.leave()
        }
        Ok(wants.into())
    }
    fn OnKeyDown(&self, ctx: Ref<ITfContext>, w: WPARAM, l: LPARAM) -> Result<BOOL> {
        let k = Key::read(w);
        if self.pass_key_down(k) {
            return Ok(false.into());
        }
        let Some(field) = self.field(ctx.as_ref(), k, k.width()) else {
            return Ok(false.into());
        };
        if k.vk == 20 {
            return Ok(false.into());
        }
        if k.shift_key() {
            return Ok(self.track_shift(ctx.as_ref(), k, l).into());
        }
        self.shift.set(false);
        let ctx = ctx.ok()?;
        let moved = self
            .state
            .origin
            .borrow()
            .as_ref()
            .is_some_and(|old| !old.matches(ctx));
        if moved {
            self.leave();
            return Ok(false.into());
        }
        if !self.interested(ctx, k) {
            return Ok(false.into());
        }
        let repeat = l.0 & (1 << 30) != 0;
        if repeat && (k.shortcut() || k.vk == 13 || k.vk == 186) {
            return Ok(true.into());
        }
        self.swallow_up.set(Some(k.vk));
        if k.width() {
            self.state.toggle_width();
            self.feedback(field, false);
            return Ok(true.into());
        }
        if k.editor() {
            self.state.edit();
            return Ok(true.into());
        }
        if k.toggle() {
            self.state.toggle();
            return Ok(true.into());
        }
        if self.state.pending.get().is_some() {
            if k.vk == 27 || self.state.queue.borrow().len() >= 32 {
                self.cancel()
            } else {
                self.state.queue.borrow_mut().push_back(k)
            }
            return Ok(true.into());
        }
        let active = self.state.origin.borrow().is_some();
        let result = edit::request(self.state.clone(), ctx, k);
        if result.is_err() {
            self.cancel();
            return Ok(active.into());
        }
        let handled = result?;
        if !handled {
            self.swallow_up.set(None);
        }
        Ok(handled.into())
    }
    fn OnTestKeyUp(&self, ctx: Ref<ITfContext>, w: WPARAM, _: LPARAM) -> Result<BOOL> {
        let k = Key::read(w);
        if k.vk == 20 {
            if let Some(field) = self.field(ctx.as_ref(), k, true) {
                self.feedback(field, true);
            }
            return Ok(false.into());
        }
        let tracked = (k.shift_key() && self.shift.get()) || self.swallow_up.get() == Some(k.vk);
        Ok((tracked && self.field(ctx.as_ref(), k, false).is_some()).into())
    }
    fn OnKeyUp(&self, ctx: Ref<ITfContext>, w: WPARAM, _: LPARAM) -> Result<BOOL> {
        let k = Key::read(w);
        if self.state.english.get()
            && self.idle()
            && !k.shift_key()
            && self.swallow_up.get() != Some(k.vk)
        {
            return Ok(false.into());
        }
        if self.field(ctx.as_ref(), k, false).is_none() {
            return Ok(false.into());
        }
        if k.shift_key() {
            if !self.shift.replace(false) || k.ctrl || k.other {
                return Ok(false.into());
            }
            let Some(ctx) = ctx.as_ref() else {
                return Ok(false.into());
            };
            if self.state.origin.borrow().is_some() {
                if edit::request(self.state.clone(), ctx, k).is_err() {
                    self.cancel();
                }
            } else {
                self.state.change_language();
            }
            return Ok(true.into());
        }
        if self.swallow_up.get() == Some(k.vk) {
            self.swallow_up.set(None);
            return Ok(true.into());
        }
        Ok(false.into())
    }
    fn OnPreservedKey(&self, _: Ref<ITfContext>, _: *const GUID) -> Result<BOOL> {
        Ok(false.into())
    }
}

impl ITfThreadMgrEventSink_Impl for Tip_Impl {
    fn OnInitDocumentMgr(&self, _: Ref<ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }
    fn OnUninitDocumentMgr(&self, _: Ref<ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }
    fn OnSetFocus(&self, current: Ref<ITfDocumentMgr>, _: Ref<ITfDocumentMgr>) -> Result<()> {
        self.leave();
        if current.as_ref().is_some() && !self.state.secure.get() {
            self.state.refresh();
        }
        Ok(())
    }
    fn OnPushContext(&self, _: Ref<ITfContext>) -> Result<()> {
        self.leave();
        Ok(())
    }
    fn OnPopContext(&self, _: Ref<ITfContext>) -> Result<()> {
        self.leave();
        Ok(())
    }
}

#[test]
fn english_leaves_shifted_text_and_application_shortcuts_to_the_host() {
    for vk in [65, 90, 49, 57, 186, 191] {
        let key = Key::test_plain(vk);
        assert!(key.pass_in_english());
        assert!(Key { shift: true, ..key }.pass_in_english());
        assert!(Key { ctrl: true, ..key }.pass_in_english());
    }
    for vk in [16, 160, 161] {
        assert!(!Key::test_plain(vk).pass_in_english());
    }
    for vk in [32, 71, 186] {
        let shortcut = Key {
            vk,
            shift: true,
            ctrl: vk != 32,
            other: false,
        };
        assert!(!shortcut.pass_in_english());
        assert!(Key {
            other: true,
            ..shortcut
        }
        .pass_in_english());
    }
}

#[test]
fn modifier_and_media_keys_do_not_cancel_a_sentence() {
    for vk in [17, 18, 0x2C, 0x5B, 0x90, 164, 0xAD, 0xAF, 0xB3] {
        assert!(Key::test_plain(vk).leaves_text_alone(), "VK {vk:#X}");
    }
    for vk in [8, 13, 37, 65, 0x66, 0x74, 186] {
        assert!(!Key::test_plain(vk).leaves_text_alone(), "VK {vk:#X}");
    }
}

#[test]
fn tone_digits_wait_for_zhuyin_but_not_for_an_unrelated_edit() {
    let plain = |vk| Key {
        vk,
        ctrl: false,
        shift: false,
        other: false,
    };
    let initial = plain(b'U'.into());
    let enter = plain(13);
    let empty = VecDeque::new();
    for digit in b"6347" {
        let tone = plain((*digit).into());
        assert!(tone.waits_for_edit(initial, &empty));
        assert!(tone.waits_for_edit(enter, &VecDeque::from([initial])));
        assert!(!tone.waits_for_edit(initial, &VecDeque::from([enter])));
        assert!(!tone.waits_for_edit(enter, &empty));
        assert!(!Key { ctrl: true, ..tone }.waits_for_edit(initial, &empty));
        assert!(!Key {
            shift: true,
            ..tone
        }
        .waits_for_edit(initial, &empty));
    }
    assert!(!plain(0x66).waits_for_edit(initial, &empty));
    assert!(enter.waits_for_edit(initial, &empty));
}

#[test]
fn right_click_opens_a_native_menu_on_a_private_desktop() {
    use std::sync::atomic::AtomicBool;
    use windows::Win32::{
        System::{StationsAndDesktops::*, Threading::GetCurrentThreadId},
        UI::WindowsAndMessaging::*,
    };
    static SEEN: AtomicBool = AtomicBool::new(false);
    unsafe extern "system" fn dismiss(_: HWND, _: u32, timer: usize, _: u32) {
        let mut data = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        let _ = KillTimer(None, timer);
        if GetGUIThreadInfo(GetCurrentThreadId(), &mut data).is_ok() {
            SEEN.store(data.flags.contains(GUI_POPUPMENUMODE), Ordering::Relaxed);
        }
        let _ = EndMenu();
    }
    let handle = std::thread::spawn(|| unsafe {
        let name = HSTRING::from(format!("JuLingMenuTest-{}", std::process::id()));
        let desk = CreateDesktopW(
            &name,
            None,
            None,
            DESKTOP_CONTROL_FLAGS(0),
            0x10000000,
            None,
        )
        .unwrap();
        SetThreadDesktop(desk).unwrap();
        let tip = Tip::new(CLASS);
        let button: ITfLangBarItemButton = Menu::new(tip.state.clone()).into();
        let timer = SetTimer(None, 0, 120, Some(dismiss));
        assert_ne!(timer, 0);
        button
            .OnClick(TF_LBI_CLK_RIGHT, POINT { x: 160, y: 320 }, std::ptr::null())
            .unwrap();
        let _ = KillTimer(None, timer);
        desk.0 as usize
    })
    .join()
    .unwrap();
    unsafe {
        CloseDesktop(HDESK(handle as _)).unwrap();
    }
    assert!(SEEN.load(Ordering::Relaxed));
}

#[test]
fn editor_is_local_versioned_and_unavailable_in_secure_mode() {
    let tip = Tip::new(CLASS);
    let path = tip.state.tool_path("JuLingEditor").unwrap();
    assert!(path.is_absolute());
    assert!(path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("JuLingEditor-"));
    tip.state.secure.set(true);
    assert!(tip.state.tool_path("JuLingEditor").is_none());
    assert!(tip.state.tool_path("JuLingUpdate").is_none());
}
