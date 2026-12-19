use super::*;
use juling_engine::Preedit;
use std::{cell::RefCell, rc::Weak};

#[cfg(test)]
mod tests;

pub(crate) struct Inline {
    context: ITfContext,
    composition: ITfComposition,
    expected: RefCell<Vec<u16>>,
    ended: Rc<Cell<bool>>,
}

#[implement(ITfCompositionSink)]
struct Sink {
    _life: Lifetime,
    state: Weak<State>,
    ended: Rc<Cell<bool>>,
}

impl ITfCompositionSink_Impl for Sink_Impl {
    fn OnCompositionTerminated(&self, ec: u32, composition: Ref<ITfComposition>) -> Result<()> {
        if self.ended.replace(true) {
            return Ok(());
        }
        let Some(state) = self.state.upgrade() else {
            return Ok(());
        };
        let current = state.inline.borrow().clone();
        if let Some(active) = current {
            if Rc::ptr_eq(&active.ended, &self.ended)
                && composition.as_ref() == Some(&active.composition)
            {
                state.inline.take();
                state.reset();
                unsafe {
                    if let Ok(range) = active.owned_range(ec) {
                        let _ = erase(&range, ec);
                    }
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
        let sink: ITfCompositionSink = Sink {
            _life: Lifetime::new(),
            state: Rc::downgrade(state),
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
            expected: RefCell::default(),
            ended,
        }))
    }

    unsafe fn owned_range(&self, ec: u32) -> Result<ITfRange> {
        let range = self.composition.GetRange()?;
        let len = self.expected.borrow().len();
        let mut actual = vec![0u16; len + 1];
        let mut count = 0;
        range.GetText(ec, 0, &mut actual, &mut count)?;
        if count as usize != len || actual[..len] != *self.expected.borrow() {
            return Err(TF_E_DISCONNECTED.into());
        }
        Ok(range)
    }

    pub(super) unsafe fn update(&self, ec: u32, preview: &Preedit) -> Result<ITfRange> {
        let range = self.owned_range(ec)?;
        let text: Vec<u16> = preview.text.encode_utf16().collect();
        let len = text.len();
        if self.ended.get() {
            return Err(TF_E_DISCONNECTED.into());
        }
        if text != *self.expected.borrow() {
            range.SetText(ec, 0, &text)?;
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
            if let Some(commit) = commit {
                let text: Vec<u16> = commit.encode_utf16().collect();
                if text != *self.expected.borrow() {
                    range.SetText(ec, 0, &text)?;
                }
                range.Collapse(ec, TF_ANCHOR_END)?;
                set_selection(&self.context, ec, range)
            } else {
                erase(&range, ec)
            }
        })();
        let end = self.composition.EndComposition(ec);
        changed.and(end)
    }

    pub(crate) fn cancel(self: Rc<Self>, client: u32) {
        if self.ended.get() {
            return;
        }
        let context = self.context.clone();
        let session: ITfEditSession = Cancel {
            _life: Lifetime::new(),
            inline: self.clone(),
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
struct Cancel {
    _life: Lifetime,
    inline: Rc<Inline>,
}

impl ITfEditSession_Impl for Cancel_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        unsafe { self.inline.finish(ec, None) }
    }
}
