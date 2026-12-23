use super::*;
mod inline;
use crate::service::{Key, State};
pub(crate) use inline::Inline;
use std::{
    cell::Cell,
    mem::ManuallyDrop,
    rc::Rc,
    time::{Duration, Instant},
};
use windows::Win32::UI::{Input::KeyboardAndMouse::GetFocus, WindowsAndMessaging::*};

#[derive(Clone, Copy, PartialEq, Debug)]
struct Focus {
    app: HWND,
    field: HWND,
}

impl Focus {
    fn now() -> Self {
        unsafe {
            Self {
                app: GetForegroundWindow(),
                field: GetFocus(),
            }
        }
    }
}

#[derive(Clone)]
pub struct Target {
    focus: Focus,
    context: ITfContext,
    range: Option<ITfRange>,
    pub at: Option<POINT>,
}

impl Target {
    pub fn matches(&self, ctx: &ITfContext) -> bool {
        self.focus == Focus::now() && self.context == *ctx
    }
    fn current(&self, state: &State) -> bool {
        if !self.matches(&self.context) || self.focus.app.is_invalid() {
            return false;
        }
        let manager = state.manager.borrow().clone();
        let Some(tm) = manager else { return false };
        unsafe {
            tm.GetFocus()
                .and_then(|d| d.GetTop())
                .is_ok_and(|ctx| ctx == self.context)
        }
    }
}

fn password_style(class: &str, style: i32) -> bool {
    let class = class.to_ascii_lowercase();
    style & ES_PASSWORD != 0
        && (class == "edit"
            || class.starts_with("richedit")
            || class.starts_with("windowsforms10.edit.")
            || class.starts_with("windowsforms10.richedit"))
}

unsafe fn password_window(hwnd: HWND) -> bool {
    if hwnd.is_invalid() {
        return false;
    }
    let style = GetWindowLongW(hwnd, GWL_STYLE);
    if style & ES_PASSWORD == 0 {
        return false;
    }
    let mut class = [0; 128];
    let len = GetClassNameW(hwnd, &mut class);
    password_style(&String::from_utf16_lossy(&class[..len as usize]), style)
}

pub fn blocked(ctx: &ITfContext) -> bool {
    unsafe {
        if password_window(GetFocus()) {
            return true;
        }
        if ctx
            .GetStatus()
            .is_ok_and(|s| s.dwDynamicFlags & (TS_SD_READONLY | TS_SD_LOADING) != 0)
        {
            return true;
        }
        if let Ok(mgr) = ctx.cast::<ITfCompartmentMgr>() {
            for id in [
                GUID_COMPARTMENT_KEYBOARD_DISABLED,
                GUID_COMPARTMENT_EMPTYCONTEXT,
            ] {
                if mgr
                    .GetCompartment(&id)
                    .and_then(|c| c.GetValue())
                    .and_then(|v| i32::try_from(&v))
                    .unwrap_or(0)
                    != 0
                {
                    return true;
                }
            }
        }
        false
    }
}

fn sensitive(s: InputScope) -> bool {
    matches!(
        s,
        IS_PASSWORD
            | IS_NUMERIC_PASSWORD
            | IS_NUMERIC_PIN
            | IS_ALPHANUMERIC_PIN
            | IS_ALPHANUMERIC_PIN_SET
            | IS_PRIVATE
    )
}

unsafe fn protected(ctx: &ITfContext, ec: u32, range: &ITfRange) -> bool {
    let scope = ctx
        .GetAppProperty(&GUID_PROP_INPUTSCOPE)
        .and_then(|p| p.GetValue(ec, range))
        .and_then(|v| IUnknown::try_from(&v))
        .and_then(|o| o.cast::<ITfInputScope>());
    let Ok(scope) = scope else { return false };
    let mut data = std::ptr::null_mut();
    let mut count = 0;
    if scope.GetInputScopes(&mut data, &mut count).is_err() {
        return true;
    }
    if data.is_null() {
        return count != 0;
    }
    let found = std::slice::from_raw_parts(data, count as usize)
        .iter()
        .copied()
        .any(sensitive);
    CoTaskMemFree(Some(data.cast()));
    found
}

unsafe fn selection(ctx: &ITfContext, ec: u32) -> Result<ITfRange> {
    let mut sel = [TF_SELECTION::default()];
    let mut count = 0;
    let result = ctx.GetSelection(ec, TF_DEFAULT_SELECTION, &mut sel, &mut count);
    let range = ManuallyDrop::take(&mut sel[0].range);
    result?;
    range
        .filter(|_| count == 1)
        .ok_or_else(|| TF_E_NOSELECTION.into())
}

fn anchor(rect: RECT, clipped: bool, bounds: Option<RECT>) -> Option<POINT> {
    if clipped
        || rect.bottom <= rect.top
        || rect.right < rect.left
        || (rect.left == 0 && rect.top == 0)
        || bounds.is_some_and(|b| {
            b.right > b.left
                && b.bottom > b.top
                && (rect.left < b.left
                    || rect.left > b.right
                    || rect.bottom <= b.top
                    || rect.top >= b.bottom)
        })
    {
        return None;
    }
    Some(POINT {
        x: rect.left,
        y: rect.bottom.checked_add(4)?,
    })
}

unsafe fn caret(ctx: &ITfContext, ec: u32, range: &ITfRange) -> Option<POINT> {
    let mut rect = RECT::default();
    let mut clipped = BOOL::default();
    let view = ctx.GetActiveView().ok()?;
    view.GetTextExt(ec, range, &mut rect, &mut clipped).ok()?;
    anchor(rect, clipped.as_bool(), view.GetScreenExt().ok())
}

#[implement(ITfEditSession)]
struct Inspect {
    _life: Lifetime,
    ctx: ITfContext,
    locate: bool,
    result: Rc<Cell<Option<Field>>>,
}

#[derive(Clone, Copy)]
pub struct Field {
    pub at: Option<POINT>,
}

impl ITfEditSession_Impl for Inspect_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        unsafe {
            let range = selection(&self.ctx, ec)?;
            if !protected(&self.ctx, ec, &range) {
                let at = if self.locate {
                    caret(&self.ctx, ec, &range)
                } else {
                    None
                };
                self.result.set(Some(Field { at }));
            }
        }
        Ok(())
    }
}

pub fn inspect(ctx: &ITfContext, client: u32, locate: bool) -> Result<Field> {
    let focus = Focus::now();
    if blocked(ctx) {
        return Err(TF_E_READONLY.into());
    }
    let result = Rc::new(Cell::new(None));
    let session: ITfEditSession = Inspect {
        _life: Lifetime::new(),
        ctx: ctx.clone(),
        locate,
        result: result.clone(),
    }
    .into();
    let read = unsafe { ctx.RequestEditSession(client, &session, TF_ES_SYNC | TF_ES_READ) };
    if Focus::now() != focus {
        return Err(TF_E_DISCONNECTED.into());
    }
    read?.ok()?;
    result.get().ok_or_else(|| TF_E_READONLY.into())
}

#[implement(ITfEditSession)]
struct Reposition {
    _life: Lifetime,
    state: std::rc::Weak<State>,
    target: Target,
    epoch: u64,
}

impl ITfEditSession_Impl for Reposition_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        let Some(state) = self.state.upgrade() else {
            return Ok(());
        };
        let current = || {
            self.epoch == state.epoch.get()
                && self.target.current(&state)
                && state
                    .origin
                    .borrow()
                    .as_ref()
                    .is_some_and(|t| t.range == self.target.range)
        };
        let ctx = &self.target.context;
        if !current() || blocked(ctx) {
            return Ok(());
        }
        let range = unsafe { selection(ctx, ec)? };
        if unsafe { protected(ctx, ec, &range) } {
            return Ok(());
        }
        let Some(point) = (unsafe { caret(ctx, ec, &range) }) else {
            return Ok(());
        };
        if current() {
            if let Some(target) = state.origin.borrow_mut().as_mut() {
                target.at = Some(point);
            }
            let inline = state.inline.borrow().is_some();
            if let Ok(mut engine) = state.engine.try_borrow_mut() {
                let result = engine.show(&state.popup, Some(point), inline);
                drop(engine);
                state.sync_icon();
                result?;
            }
        }
        Ok(())
    }
}

unsafe fn insert(ctx: &ITfContext, ec: u32, range: &ITfRange, text: &str) -> Result<()> {
    if text.is_empty() || text.contains('\0') {
        return Err(E_INVALIDARG.into());
    }
    let text: Vec<_> = text
        .replace("\r\n", "\n")
        .replace('\n', "\r\n")
        .encode_utf16()
        .collect();
    let inserted = match ctx.cast::<ITfInsertAtSelection>() {
        Ok(writer) => writer.InsertTextAtSelection(ec, INSERT_TEXT_AT_SELECTION_FLAGS(0), &text)?,
        Err(_) => {
            range.SetText(ec, 0, &text)?;
            range.clone()
        }
    };
    inserted.Collapse(ec, TF_ANCHOR_END)?;
    set_selection(ctx, ec, inserted)
}

unsafe fn set_selection(ctx: &ITfContext, ec: u32, inserted: ITfRange) -> Result<()> {
    let mut sel = [TF_SELECTION {
        range: ManuallyDrop::new(Some(inserted)),
        style: TF_SELECTIONSTYLE {
            ase: TF_AE_NONE,
            fInterimChar: false.into(),
        },
    }];
    let result = ctx.SetSelection(ec, &sel);
    ManuallyDrop::drop(&mut sel[0].range);
    result
}

#[implement(ITfEditSession)]
struct Edit {
    _life: Lifetime,
    state: Rc<State>,
    target: Target,
    key: Key,
    epoch: u64,
    start: Instant,
    handled: Rc<Cell<bool>>,
    called: Rc<Cell<bool>>,
}

impl Edit {
    unsafe fn run(&self, ec: u32, key: Key) -> Result<()> {
        let ctx = &self.target.context;
        if self.start.elapsed() > Duration::from_millis(900)
            || !self.target.current(&self.state)
            || blocked(ctx)
        {
            return Err(TF_E_DISCONNECTED.into());
        }
        let range = selection(ctx, ec)?;
        if protected(ctx, ec, &range) {
            self.handled.set(false);
            return Err(TF_E_READONLY.into());
        }
        let previous = self.state.origin.borrow().clone();
        if let Some(last) = self.state.continuation.take() {
            let adjacent = last.matches(ctx)
                && last.range.is_some_and(|old| {
                    old.IsEqualStart(ec, &range, TF_ANCHOR_START)
                        .is_ok_and(|same| same.as_bool())
                        && old
                            .IsEqualEnd(ec, &range, TF_ANCHOR_END)
                            .is_ok_and(|same| same.as_bool())
                });
            if !adjacent {
                self.state
                    .engine
                    .try_borrow_mut()
                    .map_err(|_| E_UNEXPECTED)?
                    .clear();
            }
        }
        let before = previous
            .as_ref()
            .and_then(|t| t.at)
            .or_else(|| caret(ctx, ec, &range));
        if let Some(old) = previous.as_ref().and_then(|t| t.range.as_ref()) {
            if !old.IsEqualStart(ec, &range, TF_ANCHOR_START)?.as_bool()
                || !old.IsEqualEnd(ec, &range, TF_ANCHOR_END)?.as_bool()
            {
                return Err(TF_E_DISCONNECTED.into());
            }
        }
        if previous.as_ref().is_none_or(|t| t.range.is_none())
            && self.state.queue.borrow().is_empty()
        {
            self.state
                .engine
                .try_borrow_mut()
                .map_err(|_| E_UNEXPECTED)?
                .prepare();
            if self.epoch != self.state.epoch.get() || !self.target.current(&self.state) {
                return Err(TF_E_DISCONNECTED.into());
            }
        }
        let mut engine = self
            .state
            .engine
            .try_borrow_mut()
            .map_err(|_| E_UNEXPECTED)?;
        let switch_segment = key.shift_key() && engine.wants(16, false, false);
        let was_english = engine.english_segment();
        let text = if switch_segment {
            engine.press(16, false, false)?
        } else if key.shift_key() {
            if !engine.can_switch_language() {
                return Ok(());
            }
            engine.commit_for_shift()?
        } else {
            if !engine.wants(key.vk, key.shift, key.ctrl) {
                return Ok(());
            }
            engine.press(key.vk, key.shift, key.ctrl)?
        };
        let active = engine.active();
        let committed = text.is_some() && !key.shift_key();
        let changed_segment = was_english != engine.english_segment();
        let preview = engine.preedit();
        drop(engine);
        if self.epoch != self.state.epoch.get() || !self.target.current(&self.state) {
            return Err(TF_E_DISCONNECTED.into());
        }
        let mut range = range;
        let current = self.state.inline.borrow().clone();
        if let Some(preview) = preview {
            let inline = match current {
                Some(existing) => Some(existing),
                None if previous.is_none() => Inline::start(ctx, ec, &range, &self.state),
                None => None,
            };
            if let Some(inline) = inline {
                if self.epoch != self.state.epoch.get() || !self.target.current(&self.state) {
                    inline.finish(ec, None)?;
                    return Err(TF_E_DISCONNECTED.into());
                }
                self.state.inline.replace(Some(inline.clone()));
                range = inline.update(ec, &preview)?;
            }
        } else if let Some(inline) = current {
            self.state.inline.take();
            inline.finish(ec, text.as_deref())?;
            if active {
                range = selection(ctx, ec)?;
            }
        } else if let Some(text) = text {
            self.state.origin.take();
            self.state.popup.hide();
            insert(ctx, ec, &range, &text)?;
        }
        if self.epoch != self.state.epoch.get() || !self.target.current(&self.state) {
            return Err(TF_E_DISCONNECTED.into());
        }
        if key.shift_key() && !switch_segment {
            self.state.change_language();
        } else if changed_segment {
            self.state.update_icon();
        }
        if active {
            let fresh = caret(ctx, ec, &range);
            let pos = fresh.or(before);
            if self.epoch != self.state.epoch.get() || !self.target.current(&self.state) {
                return Err(TF_E_DISCONNECTED.into());
            }
            let target = Target {
                range: Some(range),
                at: pos,
                ..self.target.clone()
            };
            self.state.origin.replace(Some(target.clone()));
            let inline = self.state.inline.borrow().is_some();
            self.state
                .engine
                .try_borrow_mut()
                .map_err(|_| E_UNEXPECTED)?
                .show(&self.state.popup, pos, inline)?;
            if fresh.is_none() && self.state.queue.borrow().is_empty() {
                let retry: ITfEditSession = Reposition {
                    _life: Lifetime::new(),
                    state: Rc::downgrade(&self.state),
                    target,
                    epoch: self.epoch,
                }
                .into();
                let _ = ctx.RequestEditSession(
                    self.state.client.get(),
                    &retry,
                    TF_ES_ASYNC | TF_ES_READ,
                );
            }
        } else {
            self.state.origin.take();
            if committed {
                if let Ok(range) = selection(ctx, ec) {
                    self.state.continuation.replace(Some(Target {
                        range: Some(range),
                        ..self.target.clone()
                    }));
                } else {
                    self.state
                        .engine
                        .try_borrow_mut()
                        .map_err(|_| E_UNEXPECTED)?
                        .clear();
                }
            }
            self.state.popup.hide();
        }
        Ok(())
    }
}

impl ITfEditSession_Impl for Edit_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        if self.called.replace(true) || self.state.epoch.get() != self.epoch {
            return Ok(());
        }
        let mut key = self.key;
        loop {
            if let Err(e) = unsafe { self.run(ec, key) } {
                if self.state.epoch.get() != self.epoch {
                    return Ok(());
                }
                if let Some(inline) = self.state.inline.take() {
                    let _ = unsafe { inline.finish(ec, None) };
                }
                self.state.reset();
                if e.code() != TF_E_READONLY
                    && e.code() != TF_E_DISCONNECTED
                    && self.target.current(&self.state)
                {
                    self.state
                        .popup
                        .show("無法在此輸入，請重新點選文字欄位", None);
                }
                break;
            }
            if self.state.epoch.get() != self.epoch {
                return Ok(());
            }
            let Some(next) = self.state.queue.borrow_mut().pop_front() else {
                break;
            };
            key = next;
            self.state.pending.set(Some(key));
        }
        self.state.pending.set(None);
        Ok(())
    }
}

pub fn request(state: Rc<State>, ctx: &ITfContext, key: Key) -> Result<bool> {
    let target = state.origin.borrow().clone().unwrap_or_else(|| Target {
        focus: Focus::now(),
        context: ctx.clone(),
        range: None,
        at: None,
    });
    if !target.matches(ctx) {
        state.reset();
        return Ok(true);
    }
    let handled = Rc::new(Cell::new(true));
    let called = Rc::new(Cell::new(false));
    let epoch = state.epoch.get();
    let session: ITfEditSession = Edit {
        _life: Lifetime::new(),
        epoch,
        state: state.clone(),
        target: target.clone(),
        key,
        start: Instant::now(),
        handled: handled.clone(),
        called: called.clone(),
    }
    .into();
    state.pending.set(Some(key));
    let ask = |flags| unsafe {
        ctx.RequestEditSession(state.client.get(), &session, flags)
            .and_then(|hr| hr.ok())
    };
    if let Err(e) = ask(TF_ES_SYNC | TF_ES_READWRITE) {
        if !called.get() && matches!(e.code(), TF_E_SYNCHRONOUS | TF_E_LOCKED) {
            if epoch != state.epoch.get() || !target.matches(ctx) || blocked(ctx) {
                state.reset();
                return Ok(false);
            }
            state.origin.replace(Some(target));
            ask(TF_ES_ASYNC | TF_ES_READWRITE)?;
        } else {
            return Err(e);
        }
    }
    Ok(handled.get())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_placeholder_rects_but_accepts_other_monitors() {
        let rect = RECT {
            left: 0,
            top: 0,
            right: 1,
            bottom: 20,
        };
        assert!(anchor(rect, false, None).is_none());
        let rect = RECT {
            left: -532,
            right: -532,
            top: 10,
            bottom: 34,
        };
        assert!(anchor(rect, true, None).is_none());
        assert_eq!(anchor(rect, false, None).unwrap().x, -532);
        assert!(anchor(
            rect,
            false,
            Some(RECT {
                left: 5,
                top: 0,
                right: 200,
                bottom: 100
            })
        )
        .is_none());
    }

    #[test]
    fn password_style_only_applies_to_edit_controls() {
        for name in [
            "Edit",
            "RICHEDIT50W",
            "RichEdit20A",
            "WindowsForms10.EDIT.app.0.123",
        ] {
            assert!(password_style(name, ES_PASSWORD));
            assert!(!password_style(name, 0));
        }
        assert!(!password_style("Chrome_RenderWidgetHostHWND", ES_PASSWORD));
    }
    #[test]
    fn shared_window_different_field_is_not_the_same_target() {
        let a = Focus {
            app: HWND(1usize as _),
            field: HWND(2usize as _),
        };
        let b = Focus {
            app: a.app,
            field: HWND(3usize as _),
        };
        assert_ne!(a, b);
    }
    #[test]
    fn password_and_pin_are_excluded() {
        for scope in [
            IS_PASSWORD,
            IS_NUMERIC_PASSWORD,
            IS_NUMERIC_PIN,
            IS_ALPHANUMERIC_PIN,
            IS_ALPHANUMERIC_PIN_SET,
            IS_PRIVATE,
        ] {
            assert!(sensitive(scope))
        }
        assert!(!sensitive(IS_DEFAULT))
    }
}
