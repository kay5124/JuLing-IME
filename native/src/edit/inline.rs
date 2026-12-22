use super::*;
use juling_engine::Preedit;
use std::{cell::RefCell, rc::Weak};

#[cfg(test)]
mod tests;

pub(crate) struct Inline {
    context: ITfContext,
    composition: ITfComposition,
    expected: Rc<RefCell<Vec<u16>>>,
    ended: Rc<Cell<bool>>,
}

#[implement(ITfCompositionSink)]
struct Sink {
    _life: Lifetime,
    state: Weak<State>,
    expected: Rc<RefCell<Vec<u16>>>,
    ended: Rc<Cell<bool>>,
}

impl ITfCompositionSink_Impl for Sink_Impl {
    fn OnCompositionTerminated(&self, ec: u32, composition: Ref<ITfComposition>) -> Result<()> {
        if self.ended.replace(true) {
            return Ok(());
        }
        let mut kept = None;
        if let Some(state) = self.state.upgrade() {
            let active = state.inline.borrow().clone();
            if let Some(active) = active.filter(|a| Rc::ptr_eq(&a.ended, &self.ended)) {
                kept = state
                    .confirm_sentence()
                    .map(|text| (text, active.context.clone()));
                state.inline.take();
                state.reset();
            }
        }
        if let Some(composition) = composition.as_ref() {
            unsafe {
                let expected = self.expected.borrow().clone();
                if let Ok(range) = verified_range(composition, ec, &expected) {
                    let _ = match kept.filter(|(_, ctx)| !protected(ctx, ec, &range)) {
                        Some((text, _)) => replace(&range, ec, &expected, &text),
                        None => erase(&range, ec),
                    };
                }
            }
        }
        Ok(())
    }
}

unsafe fn erase(range: &ITfRange, ec: u32) -> Result<()> {
    let empty = [0u16];
    range.SetText(ec, 0, &empty[..0])
}

unsafe fn replace(range: &ITfRange, ec: u32, current: &[u16], text: &str) -> Result<()> {
    let text: Vec<u16> = text.encode_utf16().collect();
    if text != current {
        range.SetText(ec, 0, &text)?;
    }
    Ok(())
}

unsafe fn position(
    range: &ITfRange,
    ec: u32,
    len: usize,
    start: usize,
    end: usize,
) -> Result<ITfRange> {
    if start > end || end > len || len > i32::MAX as usize {
        return Err(E_INVALIDARG.into());
    }
    let target = range.Clone()?;
    let mut moved = 0;
    let back = end as i32 - len as i32;
    if back != 0 {
        target.ShiftEnd(ec, back, &mut moved, std::ptr::null())?;
        if moved != back {
            return Err(TF_E_DISCONNECTED.into());
        }
    }
    if start != 0 {
        target.ShiftStart(ec, start as i32, &mut moved, std::ptr::null())?;
        if moved != start as i32 {
            return Err(TF_E_DISCONNECTED.into());
        }
    }
    Ok(target)
}

unsafe fn contents(range: &ITfRange, ec: u32, limit: usize) -> Result<Vec<u16>> {
    let mut actual = vec![0u16; limit + 1];
    let mut count = 0;
    range.GetText(ec, 0, &mut actual, &mut count)?;
    actual.truncate(count as usize);
    Ok(actual)
}

unsafe fn verified_range(
    composition: &ITfComposition,
    ec: u32,
    expected: &[u16],
) -> Result<ITfRange> {
    let range = composition.GetRange()?;
    if contents(&range, ec, expected.len())? != expected {
        return Err(TF_E_DISCONNECTED.into());
    }
    Ok(range)
}

impl Inline {
    pub(super) unsafe fn start(
        ctx: &ITfContext,
        ec: u32,
        range: &ITfRange,
        state: &Rc<State>,
    ) -> Option<Rc<Self>> {
        if !range.IsEmpty(ec).ok()?.as_bool() {
            return None;
        }
        let owner = ctx.cast::<ITfContextComposition>().ok()?;
        let ended = Rc::new(Cell::new(false));
        let expected = Rc::new(RefCell::default());
        let sink: ITfCompositionSink = Sink {
            _life: Lifetime::new(),
            state: Rc::downgrade(state),
            expected: expected.clone(),
            ended: ended.clone(),
        }
        .into();
        let composition = owner.StartComposition(ec, range, &sink).ok()?;
        if ended.get() {
            return None;
        }
        Some(Rc::new(Self {
            context: ctx.clone(),
            composition,
            expected,
            ended,
        }))
    }

    unsafe fn owned_range(&self, ec: u32) -> Result<ITfRange> {
        let expected = self.expected.borrow().clone();
        verified_range(&self.composition, ec, &expected)
    }

    pub(super) unsafe fn update(&self, ec: u32, preview: &Preedit) -> Result<ITfRange> {
        if protected(&self.context, ec, &self.composition.GetRange()?) {
            return Err(TF_E_READONLY.into());
        }
        let range = self.owned_range(ec)?;
        let text: Vec<u16> = preview.text.encode_utf16().collect();
        let len = text.len();
        if self.ended.get() {
            return Err(TF_E_DISCONNECTED.into());
        }
        if text != *self.expected.borrow() {
            range.SetText(ec, 0, &text)?;
            let actual = contents(&self.composition.GetRange()?, ec, len)?;
            if actual != text {
                if text.starts_with(&actual) {
                    self.expected.replace(actual);
                }
                return Err(TF_E_DISCONNECTED.into());
            }
            self.expected.replace(text);
        }
        if self.ended.get() {
            return Err(TF_E_DISCONNECTED.into());
        }
        let selected = position(
            &self.composition.GetRange()?,
            ec,
            len,
            preview.start,
            preview.end,
        )?;
        set_selection(&self.context, ec, selected.clone())?;
        Ok(selected)
    }

    pub(super) unsafe fn finish(&self, ec: u32, commit: Option<&str>) -> Result<()> {
        if self.ended.replace(true) {
            return Err(TF_E_DISCONNECTED.into());
        }
        let changed = (|| -> Result<()> {
            let range = self.owned_range(ec)?;
            if let Some(commit) = commit.filter(|_| !protected(&self.context, ec, &range)) {
                let current = self.expected.borrow().clone();
                replace(&range, ec, &current, commit)?;
                range.Collapse(ec, TF_ANCHOR_END)?;
                set_selection(&self.context, ec, range)
            } else {
                erase(&range, ec)
            }
        })();
        let end = self.composition.EndComposition(ec);
        changed.and(end)
    }

    pub(crate) fn close(self: Rc<Self>, client: u32, commit: Option<String>) {
        if self.ended.get() {
            return;
        }
        let context = self.context.clone();
        let session: ITfEditSession = Close {
            _life: Lifetime::new(),
            inline: self.clone(),
            commit,
        }
        .into();
        unsafe {
            let run = |flags| {
                context
                    .RequestEditSession(client, &session, flags)
                    .and_then(|hr| hr.ok())
            };
            if run(TF_ES_SYNC | TF_ES_READWRITE).is_err() && !self.ended.get() {
                let _ = run(TF_ES_ASYNC | TF_ES_READWRITE);
            }
        }
    }
}

#[implement(ITfEditSession)]
struct Close {
    _life: Lifetime,
    inline: Rc<Inline>,
    commit: Option<String>,
}

impl ITfEditSession_Impl for Close_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        unsafe { self.inline.finish(ec, self.commit.as_deref()) }
    }
}
