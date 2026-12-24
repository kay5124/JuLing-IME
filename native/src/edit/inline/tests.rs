use super::*;
mod language;
mod leaving;
mod published;

#[derive(Default)]
struct Document {
    text: RefCell<Vec<u16>>,
    selection: Cell<TS_SELECTION_ACP>,
    truncate: Cell<bool>,
    scope: Cell<Option<InputScope>>,
    locked: Cell<bool>,
    lock_requests: Cell<usize>,
    no_selection: Cell<bool>,
}

#[implement(ITfInputScope)]
struct Scope(InputScope);

impl ITfInputScope_Impl for Scope_Impl {
    fn GetInputScopes(&self, data: *mut *mut InputScope, count: *mut u32) -> Result<()> {
        unsafe {
            let p = CoTaskMemAlloc(size_of::<InputScope>()).cast::<InputScope>();
            if p.is_null() {
                return Err(E_OUTOFMEMORY.into());
            }
            p.write(self.0);
            *data = p;
            *count = 1;
        }
        Ok(())
    }
    fn GetPhrase(&self, _: *mut *mut BSTR, _: *mut u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn GetRegularExpression(&self) -> Result<BSTR> {
        Err(E_NOTIMPL.into())
    }
    fn GetSRGS(&self) -> Result<BSTR> {
        Err(E_NOTIMPL.into())
    }
    fn GetXML(&self) -> Result<BSTR> {
        Err(E_NOTIMPL.into())
    }
}

#[implement(ITextStoreACP)]
struct TextStore {
    doc: Rc<Document>,
    sink: RefCell<Option<ITextStoreACPSink>>,
}

impl ITextStoreACP_Impl for TextStore_Impl {
    fn AdviseSink(&self, _riid: *const GUID, punk: Ref<IUnknown>, _dwmask: u32) -> Result<()> {
        self.sink.replace(Some(punk.ok()?.cast()?));
        Ok(())
    }
    fn UnadviseSink(&self, _punk: Ref<IUnknown>) -> Result<()> {
        self.sink.take();
        Ok(())
    }
    fn RequestLock(&self, dwlockflags: u32) -> Result<HRESULT> {
        self.doc.lock_requests.set(self.doc.lock_requests.get() + 1);
        if self.doc.locked.get() {
            return Ok(TS_E_SYNCHRONOUS);
        }
        let sink = self.sink.borrow().clone().ok_or(E_FAIL)?;
        unsafe {
            sink.OnLockGranted(TEXT_STORE_LOCK_FLAGS(dwlockflags))?;
        }
        Ok(S_OK)
    }
    fn GetStatus(&self) -> Result<TS_STATUS> {
        Ok(TS_STATUS::default())
    }
    fn QueryInsert(
        &self,
        acpteststart: i32,
        acptestend: i32,
        _cch: u32,
        pacpresultstart: *mut i32,
        pacpresultend: *mut i32,
    ) -> Result<()> {
        unsafe {
            *pacpresultstart = acpteststart;
            *pacpresultend = acptestend;
        }
        Ok(())
    }
    fn GetSelection(
        &self,
        _ulindex: u32,
        _ulcount: u32,
        pselection: *mut TS_SELECTION_ACP,
        pcfetched: *mut u32,
    ) -> Result<()> {
        unsafe {
            *pselection = self.doc.selection.get();
            *pcfetched = u32::from(!self.doc.no_selection.get());
        }
        Ok(())
    }
    fn SetSelection(&self, _ulcount: u32, pselection: *const TS_SELECTION_ACP) -> Result<()> {
        unsafe {
            self.doc.selection.set(*pselection);
        }
        Ok(())
    }
    fn GetText(
        &self,
        acpstart: i32,
        acpend: i32,
        pchplain: PWSTR,
        cchplainreq: u32,
        pcchplainret: *mut u32,
        prgruninfo: *mut TS_RUNINFO,
        cruninforeq: u32,
        pcruninforet: *mut u32,
        pacpnext: *mut i32,
    ) -> Result<()> {
        let text = self.doc.text.borrow();
        let end = if acpend < 0 {
            text.len()
        } else {
            acpend as usize
        };
        let part = text.get(acpstart as usize..end).ok_or(TS_E_INVALIDPOS)?;
        let n = if cchplainreq > 0 {
            part.len().min(cchplainreq as usize)
        } else {
            part.len()
        };
        unsafe {
            if cchplainreq > 0 {
                std::ptr::copy_nonoverlapping(part.as_ptr(), pchplain.0, n);
            }
            if !pcchplainret.is_null() {
                *pcchplainret = if cchplainreq > 0 { n as u32 } else { 0 };
            }
            if cruninforeq > 0 {
                *prgruninfo = TS_RUNINFO {
                    uCount: n as u32,
                    r#type: TS_RT_PLAIN,
                };
            }
            if !pcruninforet.is_null() {
                *pcruninforet = u32::from(cruninforeq > 0 && n > 0);
            }
            *pacpnext = acpstart + n as i32;
        }
        Ok(())
    }
    fn SetText(
        &self,
        _dwflags: u32,
        acpstart: i32,
        acpend: i32,
        pchtext: &PCWSTR,
        cch: u32,
    ) -> Result<TS_TEXTCHANGE> {
        let input = if cch == 0 {
            &[][..]
        } else {
            unsafe { std::slice::from_raw_parts(pchtext.0, cch as usize) }
        };
        let input = if self.doc.truncate.get() && input.len() > 1 {
            &input[..1]
        } else {
            input
        };
        let mut text = self.doc.text.borrow_mut();
        if text.get(acpstart as usize..acpend as usize).is_none() {
            return Err(TS_E_INVALIDPOS.into());
        }
        text.splice(acpstart as usize..acpend as usize, input.iter().copied());
        let mut selection = self.doc.selection.get();
        let adjust = |pos: i32| {
            if pos <= acpstart {
                pos
            } else {
                acpstart + input.len() as i32 + (pos - acpend).max(0)
            }
        };
        selection.acpStart = adjust(selection.acpStart);
        selection.acpEnd = adjust(selection.acpEnd);
        self.doc.selection.set(selection);
        Ok(TS_TEXTCHANGE {
            acpStart: acpstart,
            acpOldEnd: acpend,
            acpNewEnd: acpstart + input.len() as i32,
        })
    }
    fn GetFormattedText(&self, _acpstart: i32, _acpend: i32) -> Result<IDataObject> {
        Err(E_NOTIMPL.into())
    }
    fn GetEmbedded(
        &self,
        _acppos: i32,
        _rguidservice: *const GUID,
        _riid: *const GUID,
    ) -> Result<IUnknown> {
        Err(E_NOTIMPL.into())
    }
    fn QueryInsertEmbedded(
        &self,
        _pguidservice: *const GUID,
        _pformatetc: *const FORMATETC,
    ) -> Result<BOOL> {
        Err(E_NOTIMPL.into())
    }
    fn InsertEmbedded(
        &self,
        _dwflags: u32,
        _acpstart: i32,
        _acpend: i32,
        _pdataobject: Ref<IDataObject>,
    ) -> Result<TS_TEXTCHANGE> {
        Err(E_NOTIMPL.into())
    }
    fn InsertTextAtSelection(
        &self,
        dwflags: u32,
        pchtext: &PCWSTR,
        cch: u32,
        pacpstart: *mut i32,
        pacpend: *mut i32,
        pchange: *mut TS_TEXTCHANGE,
    ) -> Result<()> {
        let sel = self.doc.selection.get();
        unsafe {
            if !pacpstart.is_null() {
                *pacpstart = sel.acpStart;
            }
            if !pacpend.is_null() {
                *pacpend = sel.acpEnd;
            }
            if dwflags & TS_IAS_QUERYONLY == 0 {
                let change = self.SetText(0, sel.acpStart, sel.acpEnd, pchtext, cch)?;
                if !pchange.is_null() {
                    *pchange = change;
                }
            }
        }
        Ok(())
    }
    fn InsertEmbeddedAtSelection(
        &self,
        _dwflags: u32,
        _pdataobject: Ref<IDataObject>,
        _pacpstart: *mut i32,
        _pacpend: *mut i32,
        _pchange: *mut TS_TEXTCHANGE,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn RequestSupportedAttrs(
        &self,
        _dwflags: u32,
        _cfilterattrs: u32,
        _pafilterattrs: *const GUID,
    ) -> Result<()> {
        Ok(())
    }
    fn RequestAttrsAtPosition(
        &self,
        _acppos: i32,
        _cfilterattrs: u32,
        _pafilterattrs: *const GUID,
        _dwflags: u32,
    ) -> Result<()> {
        Ok(())
    }
    fn RequestAttrsTransitioningAtPosition(
        &self,
        _acppos: i32,
        _cfilterattrs: u32,
        _pafilterattrs: *const GUID,
        _dwflags: u32,
    ) -> Result<()> {
        Ok(())
    }
    fn FindNextAttrTransition(
        &self,
        _acpstart: i32,
        _acphalt: i32,
        _cfilterattrs: u32,
        _pafilterattrs: *const GUID,
        _dwflags: u32,
        _pacpnext: *mut i32,
        _pffound: *mut BOOL,
        _plfoundoffset: *mut i32,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn RetrieveRequestedAttrs(
        &self,
        count: u32,
        attrs: *mut TS_ATTRVAL,
        pcfetched: *mut u32,
    ) -> Result<()> {
        unsafe {
            *pcfetched = 0;
            if let Some(scope) = self.doc.scope.get().filter(|_| count > 0) {
                let input: ITfInputScope = Scope(scope).into();
                attrs.write(TS_ATTRVAL {
                    idAttr: GUID_PROP_INPUTSCOPE,
                    dwOverlapId: 0,
                    varValue: input.cast::<IUnknown>()?.into(),
                });
                *pcfetched = 1;
            }
        }
        Ok(())
    }
    fn GetEndACP(&self) -> Result<i32> {
        Ok(self.doc.text.borrow().len() as i32)
    }
    fn GetActiveView(&self) -> Result<u32> {
        Ok(1)
    }
    fn GetACPFromPoint(&self, _vcview: u32, _ptscreen: *const POINT, _dwflags: u32) -> Result<i32> {
        Err(E_NOTIMPL.into())
    }
    fn GetTextExt(
        &self,
        _vcview: u32,
        _acpstart: i32,
        _acpend: i32,
        _prc: *mut RECT,
        _pfclipped: *mut BOOL,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn GetScreenExt(&self, _vcview: u32) -> Result<RECT> {
        Err(E_NOTIMPL.into())
    }
    fn GetWnd(&self, _vcview: u32) -> Result<HWND> {
        Ok(HWND::default())
    }
}

#[implement(ITfEditSession)]
struct Step(Box<dyn Fn(u32) -> Result<()>>);
impl ITfEditSession_Impl for Step_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        (self.0)(ec)
    }
}

unsafe fn check_english_passthrough(ctx: &ITfContext, client: u32, doc: &Document) -> Result<()> {
    let (keys, live) = crate::service::Tip::test_keys(client);
    let tap_shift = |shift| -> Result<()> {
        let key = WPARAM(shift);
        assert!(keys.OnTestKeyDown(ctx, key, LPARAM(0))?.as_bool());
        assert!(keys.OnKeyDown(ctx, key, LPARAM(0))?.as_bool());
        assert!(keys.OnTestKeyUp(ctx, key, LPARAM(0))?.as_bool());
        assert!(keys.OnKeyUp(ctx, key, LPARAM(0))?.as_bool());
        Ok(())
    };
    tap_shift(160)?;
    assert!(live.english.get());
    let locks = doc.lock_requests.get();
    for vk in [65, 90, 48, 57, 96, 186, 191, 32, 8, 13, 17, 18, 91] {
        let key = WPARAM(vk);
        assert!(!keys.OnTestKeyDown(ctx, key, LPARAM(0))?.as_bool());
        assert!(!keys.OnKeyDown(ctx, key, LPARAM(0))?.as_bool());
        assert!(!keys.OnTestKeyUp(ctx, key, LPARAM(0))?.as_bool());
        assert!(!keys.OnKeyUp(ctx, key, LPARAM(0))?.as_bool());
    }
    assert_eq!(doc.lock_requests.get(), locks);
    assert!(live.origin.borrow().is_none() && !live.engine.borrow().active());
    assert!(live.pending.get().is_none() && live.queue.borrow().is_empty());
    let shift = WPARAM(16);
    assert!(keys.OnKeyDown(ctx, shift, LPARAM(0))?.as_bool());
    assert!(!keys.OnTestKeyDown(ctx, WPARAM(65), LPARAM(0))?.as_bool());
    assert!(!keys.OnTestKeyUp(ctx, shift, LPARAM(0))?.as_bool());
    assert!(live.english.get());
    tap_shift(161)?;
    assert!(!live.english.get());
    doc.no_selection.set(true);
    assert_eq!(
        inspect(ctx, client, false).err().unwrap().code(),
        TF_E_NOSELECTION
    );
    tap_shift(16)?;
    let locks = doc.lock_requests.get();
    assert!(!keys.OnTestKeyDown(ctx, WPARAM(65), LPARAM(0))?.as_bool());
    assert_eq!(doc.lock_requests.get(), locks);
    doc.no_selection.set(false);
    assert!(live.english.get());
    assert!(!keys.OnTestKeyDown(ctx, WPARAM(65), LPARAM(0))?.as_bool());
    tap_shift(160)?;
    doc.locked.set(true);
    assert!(matches!(
        inspect(ctx, client, false).err().unwrap().code(),
        TF_E_SYNCHRONOUS | TF_E_LOCKED
    ));
    tap_shift(161)?;
    doc.locked.set(false);
    assert!(live.english.get());
    assert!(!keys.OnTestKeyDown(ctx, WPARAM(65), LPARAM(0))?.as_bool());
    assert!(keys.OnKeyDown(ctx, shift, LPARAM(0))?.as_bool());
    doc.scope.set(Some(IS_PASSWORD));
    assert!(!keys.OnTestKeyUp(ctx, shift, LPARAM(0))?.as_bool());
    assert!(!keys.OnKeyUp(ctx, shift, LPARAM(0))?.as_bool());
    assert!(live.english.get());
    doc.scope.set(None);
    tap_shift(16)?;
    assert!(keys.OnTestKeyDown(ctx, WPARAM(65), LPARAM(0))?.as_bool());
    Ok(())
}

struct Host {
    tm: ITfThreadMgr,
    client: u32,
    doc: Rc<Document>,
    manager: ITfDocumentMgr,
    ctx: ITfContext,
}

/// 呼叫前需先 CoInitializeEx。
unsafe fn open_document() -> Result<Host> {
    let tm: ITfThreadMgr = CoCreateInstance(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER)?;
    let mut client = 0;
    tm.cast::<ITfThreadMgrEx>()?
        .ActivateEx(&mut client, TF_TMAE_NOACTIVATETIP)?;
    let doc = Rc::new(Document::default());
    doc.text.replace("前後".encode_utf16().collect());
    doc.selection.set(TS_SELECTION_ACP {
        acpStart: 1,
        acpEnd: 1,
        ..Default::default()
    });
    let store: ITextStoreACP = TextStore {
        doc: doc.clone(),
        sink: RefCell::default(),
    }
    .into();
    let manager = tm.CreateDocumentMgr()?;
    let mut context = None;
    let mut cookie = 0;
    manager.CreateContext(
        client,
        0,
        &store.cast::<IUnknown>()?,
        &mut context,
        &mut cookie,
    )?;
    let ctx = context.unwrap();
    manager.Push(&ctx)?;
    Ok(Host {
        tm,
        client,
        doc,
        manager,
        ctx,
    })
}

#[test]
fn real_tsf_composition_in_middle_of_existing_text() -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let Host {
            tm,
            client,
            doc,
            manager,
            ctx,
        } = open_document()?;
        assert!(inspect(&ctx, client, true).is_ok());
        language::check_language_bar(&ctx, client)?;
        check_english_passthrough(&ctx, client, &doc)?;
        let (keys, live) = crate::service::Tip::test_keys(client);
        let target = Target {
            focus: Focus::now(),
            context: ctx.clone(),
            range: None,
            at: None,
        };
        doc.locked.set(true);
        assert!(!keys.OnTestKeyDown(&ctx, WPARAM(85), LPARAM(0))?.as_bool());
        live.origin.replace(Some(target));
        live.pending.set(Some(Key::test_plain(85)));
        let epoch = live.epoch.get();
        assert!(keys.OnTestKeyDown(&ctx, WPARAM(54), LPARAM(0))?.as_bool());
        assert!(keys.OnKeyDown(&ctx, WPARAM(54), LPARAM(0))?.as_bool());
        assert!(keys.OnTestKeyUp(&ctx, WPARAM(54), LPARAM(0))?.as_bool());
        assert!(keys.OnKeyUp(&ctx, WPARAM(54), LPARAM(0))?.as_bool());
        assert_eq!(live.queue.borrow().front().unwrap().vk, 54);
        assert_eq!(live.epoch.get(), epoch);
        assert!(live.origin.borrow().is_some());
        doc.locked.set(false);
        doc.scope.set(Some(IS_PASSWORD));
        assert!(inspect(&ctx, client, false).is_err());
        for vk in [65, 49, 186, 16, 20, 32, 71, 191] {
            let key = WPARAM(vk);
            assert!(!keys.OnTestKeyDown(&ctx, key, LPARAM(0))?.as_bool());
            assert!(!keys.OnKeyDown(&ctx, key, LPARAM(0))?.as_bool());
            assert!(!keys.OnTestKeyUp(&ctx, key, LPARAM(0))?.as_bool());
            assert!(!keys.OnKeyUp(&ctx, key, LPARAM(0))?.as_bool());
        }
        assert!(!live.english.get());
        assert!(live.origin.borrow().is_none());
        assert!(!live.engine.borrow().active());
        assert!(live.pending.get().is_none() && live.queue.borrow().is_empty());
        doc.scope.set(Some(IS_NUMERIC_PIN));
        assert!(inspect(&ctx, client, true).is_err());
        doc.scope.set(None);
        assert!(inspect(&ctx, client, false).is_ok());
        drop(keys);
        drop(live);
        let state = crate::service::Tip::test_state();
        let step = |preview: &str, start, end, commit: Option<&'static str>| -> Result<()> {
            let state = state.clone();
            let target = ctx.clone();
            let preview = Preedit {
                text: preview.to_owned(),
                start,
                end,
            };
            let session: ITfEditSession = Step(Box::new(move |ec| {
                let range = selection(&target, ec)?;
                let active = state.inline.borrow().clone();
                let active = match active {
                    Some(a) => a,
                    None => Inline::start(&target, ec, &range, &state).ok_or(E_FAIL)?,
                };
                state.inline.replace(Some(active.clone()));
                if let Some(commit) = commit {
                    state.inline.take();
                    active.finish(ec, (!commit.is_empty()).then_some(commit))
                } else {
                    active.update(ec, &preview).map(|_| ())
                }
            }))
            .into();
            ctx.RequestEditSession(client, &session, TF_ES_SYNC | TF_ES_READWRITE)?
                .ok()
        };
        let check = |text: &str, start, end| {
            assert_eq!(String::from_utf16_lossy(&doc.text.borrow()), text);
            let sel = doc.selection.get();
            assert_eq!((sel.acpStart, sel.acpEnd), (start, end));
        };
        step("ㄓ", 1, 1, None)?;
        check("前ㄓ後", 2, 2);
        step("中國", 2, 2, None)?;
        check("前中國後", 3, 3);
        step("中國", 0, 1, None)?;
        check("前中國後", 1, 2);
        step("中A國", 2, 2, None)?;
        check("前中A國後", 3, 3);
        step("", 0, 0, Some("中A国"))?;
        check("前中A国後", 4, 4);
        step("ㄅ", 1, 1, None)?;
        step("", 0, 0, Some(""))?;
        assert_eq!(String::from_utf16_lossy(&doc.text.borrow()), "前中A国後");
        state.client.set(client);
        step("ㄉ", 1, 1, None)?;
        doc.scope.set(Some(IS_PASSWORD));
        assert!(step("大", 1, 1, None).is_err());
        state.reset();
        assert_eq!(String::from_utf16_lossy(&doc.text.borrow()), "前中A国後");
        doc.scope.set(None);
        step("ㄉ", 1, 1, None)?;
        doc.scope.set(Some(IS_PASSWORD));
        step("", 0, 0, Some("大"))?;
        assert_eq!(String::from_utf16_lossy(&doc.text.borrow()), "前中A国後");
        doc.scope.set(None);
        doc.truncate.set(true);
        assert!(step("注音", 2, 2, None).is_err());
        state.reset();
        doc.truncate.set(false);
        assert_eq!(String::from_utf16_lossy(&doc.text.borrow()), "前中A国後");
        step("ㄓ", 1, 1, None)?;
        let pending = state.inline.take().unwrap();
        doc.scope.set(Some(IS_PASSWORD));
        let owner = ctx.cast::<ITfContextOwnerCompositionServices>()?;
        owner.TerminateComposition(None).expect("終止待清除的組字");
        assert!(pending.ended.get());
        pending.close(client, None);
        assert_eq!(String::from_utf16_lossy(&doc.text.borrow()), "前中A国後");
        doc.scope.set(None);
        doc.selection.set(TS_SELECTION_ACP {
            acpStart: 1,
            acpEnd: 1,
            ..Default::default()
        });
        step("ㄓ", 1, 1, None)?;
        doc.scope.set(Some(IS_PASSWORD));
        let composition = state.inline.borrow().as_ref().unwrap().composition.clone();
        let replace: ITfEditSession = Step(Box::new(move |ec| {
            composition.GetRange()?.SetText(ec, 0, &[u16::from(b'@')])
        }))
        .into();
        ctx.RequestEditSession(client, &replace, TF_ES_SYNC | TF_ES_READWRITE)?
            .ok()?;
        assert_eq!(String::from_utf16_lossy(&doc.text.borrow()), "前@中A国後");
        state.reset();
        assert_eq!(String::from_utf16_lossy(&doc.text.borrow()), "前@中A国後");
        doc.scope.set(None);
        doc.selection.set(TS_SELECTION_ACP {
            acpStart: 1,
            acpEnd: 3,
            ..Default::default()
        });
        assert!(step("ㄊ", 1, 1, None).is_err());
        check("前@中A国後", 1, 3);
        leaving::check_leaving(&ctx, client, &doc)?;
        manager.Pop(TF_POPF_ALL)?;
        tm.Deactivate()?;
    }
    unsafe { CoUninitialize() };
    Ok(())
}
