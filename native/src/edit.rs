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

pub fn blocked(ctx: &ITfContext) -> bool {
    unsafe {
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

unsafe fn caret(ctx: &ITfContext, ec: u32, range: &ITfRange) -> Option<POINT> {
    let mut rect = RECT::default();
    let mut clipped = BOOL::default();
    ctx.GetActiveView()
        .ok()?
        .GetTextExt(ec, range, &mut rect, &mut clipped)
        .ok()?;
    (!clipped.as_bool() && rect.bottom > rect.top).then_some(POINT {
        x: rect.left,
        y: rect.bottom + 4,
    })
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
        if let Some(old) = previous.as_ref().and_then(|t| t.range.as_ref()) {
            if !old.IsEqualStart(ec, &range, TF_ANCHOR_START)?.as_bool()
                || !old.IsEqualEnd(ec, &range, TF_ANCHOR_END)?.as_bool()
            {
                return Err(TF_E_DISCONNECTED.into());
            }
        }
        if previous.is_none() && self.state.queue.borrow().is_empty() {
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
            let pos = caret(ctx, ec, &range);
            if self.epoch != self.state.epoch.get() || !self.target.current(&self.state) {
                return Err(TF_E_DISCONNECTED.into());
            }
            self.state.origin.replace(Some(Target {
                range: Some(range),
                ..self.target.clone()
            }));
            let inline = self.state.inline.borrow().is_some();
            self.state
                .engine
                .try_borrow_mut()
                .map_err(|_| E_UNEXPECTED)?
                .show(&self.state.popup, pos, inline)?;
        } else {
            self.state.origin.take();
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
    });
    if !target.matches(ctx) {
        state.reset();
        return Ok(true);
    }
    let handled = Rc::new(Cell::new(true));
    let called = Rc::new(Cell::new(false));
    let session: ITfEditSession = Edit {
        _life: Lifetime::new(),
        epoch: state.epoch.get(),
        state: state.clone(),
        target,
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
        for scope in [IS_PASSWORD, IS_NUMERIC_PASSWORD, IS_NUMERIC_PIN, IS_PRIVATE] {
            assert!(sensitive(scope))
        }
        assert!(!sensitive(IS_DEFAULT))
    }
}
