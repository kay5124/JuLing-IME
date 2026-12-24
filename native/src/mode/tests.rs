use super::*;
use crate::{
    bridge::Runtime,
    menu::Menu,
    service::{State, Tip},
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

const NATIVE: i32 = TF_CONVERSIONMODE_NATIVE as i32;
const FULL: i32 = TF_CONVERSIONMODE_FULLSHAPE as i32;
const CLIENT: u32 = 7;

#[test]
fn every_mode_maps_to_the_flags_other_programs_read() {
    for (english, full_width, expected) in [
        (false, false, NATIVE),
        (false, true, NATIVE | FULL),
        (true, false, 0),
        (true, true, FULL),
    ] {
        for simplified in [false, true] {
            let mode = BarMode {
                english,
                simplified,
                full_width,
            };
            assert_eq!(conversion(mode, 0), expected);
            assert_eq!(conversion(mode, NATIVE | FULL), expected);
            let symbol = TF_CONVERSIONMODE_SYMBOL as i32;
            assert_eq!(conversion(mode, symbol | NATIVE), symbol | expected);
        }
    }
}

#[derive(Default)]
struct Fields {
    values: RefCell<HashMap<GUID, i32>>,
    writes: Cell<usize>,
    fail: Cell<bool>,
}

impl Fields {
    fn get(&self, id: GUID) -> Option<i32> {
        self.values.borrow().get(&id).copied()
    }
    fn set(&self, id: GUID, value: i32) {
        self.values.borrow_mut().insert(id, value);
    }
}

#[implement(ITfCompartment)]
struct Field(Rc<Fields>, GUID);

impl ITfCompartment_Impl for Field_Impl {
    fn SetValue(&self, client: u32, value: *const VARIANT) -> Result<()> {
        if self.0.fail.get() {
            return Err(E_UNEXPECTED.into());
        }
        assert_eq!(client, CLIENT);
        self.0.writes.set(self.0.writes.get() + 1);
        self.0.set(self.1, i32::try_from(unsafe { &*value })?);
        Ok(())
    }
    fn GetValue(&self) -> Result<VARIANT> {
        Ok(self.0.get(self.1).map(VARIANT::from).unwrap_or_default())
    }
}

/// 只提供啟用流程用得到的介面；句翎不該碰到的一律回報未實作。
#[implement(ITfThreadMgr, ITfCompartmentMgr, ITfKeystrokeMgr)]
struct Thread(Rc<Fields>);

impl ITfCompartmentMgr_Impl for Thread_Impl {
    fn GetCompartment(&self, id: *const GUID) -> Result<ITfCompartment> {
        Ok(Field(self.0.clone(), unsafe { *id }).into())
    }
    fn ClearCompartment(&self, _: u32, _: *const GUID) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn EnumCompartments(&self) -> Result<IEnumGUID> {
        Err(E_NOTIMPL.into())
    }
}

impl ITfThreadMgr_Impl for Thread_Impl {
    fn Activate(&self) -> Result<u32> {
        Err(E_NOTIMPL.into())
    }
    fn Deactivate(&self) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn CreateDocumentMgr(&self) -> Result<ITfDocumentMgr> {
        Err(E_NOTIMPL.into())
    }
    fn EnumDocumentMgrs(&self) -> Result<IEnumTfDocumentMgrs> {
        Err(E_NOTIMPL.into())
    }
    fn GetFocus(&self) -> Result<ITfDocumentMgr> {
        Err(E_NOTIMPL.into())
    }
    fn SetFocus(&self, _: Ref<ITfDocumentMgr>) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn AssociateFocus(&self, _: HWND, _: Ref<ITfDocumentMgr>) -> Result<ITfDocumentMgr> {
        Err(E_NOTIMPL.into())
    }
    fn IsThreadFocus(&self) -> Result<BOOL> {
        Err(E_NOTIMPL.into())
    }
    fn GetFunctionProvider(&self, _: *const GUID) -> Result<ITfFunctionProvider> {
        Err(E_NOTIMPL.into())
    }
    fn EnumFunctionProviders(&self) -> Result<IEnumTfFunctionProviders> {
        Err(E_NOTIMPL.into())
    }
    fn GetGlobalCompartment(&self) -> Result<ITfCompartmentMgr> {
        Err(E_NOTIMPL.into())
    }
}

impl ITfKeystrokeMgr_Impl for Thread_Impl {
    fn AdviseKeyEventSink(&self, _: u32, _: Ref<ITfKeyEventSink>, _: BOOL) -> Result<()> {
        Ok(())
    }
    fn UnadviseKeyEventSink(&self, _: u32) -> Result<()> {
        Ok(())
    }
    fn GetForeground(&self) -> Result<GUID> {
        Err(E_NOTIMPL.into())
    }
    fn TestKeyDown(&self, _: WPARAM, _: LPARAM) -> Result<BOOL> {
        Err(E_NOTIMPL.into())
    }
    fn TestKeyUp(&self, _: WPARAM, _: LPARAM) -> Result<BOOL> {
        Err(E_NOTIMPL.into())
    }
    fn KeyDown(&self, _: WPARAM, _: LPARAM) -> Result<BOOL> {
        Err(E_NOTIMPL.into())
    }
    fn KeyUp(&self, _: WPARAM, _: LPARAM) -> Result<BOOL> {
        Err(E_NOTIMPL.into())
    }
    fn GetPreservedKey(&self, _: Ref<ITfContext>, _: *const TF_PRESERVEDKEY) -> Result<GUID> {
        Err(E_NOTIMPL.into())
    }
    fn IsPreservedKey(&self, _: *const GUID, _: *const TF_PRESERVEDKEY) -> Result<BOOL> {
        Err(E_NOTIMPL.into())
    }
    fn PreserveKey(
        &self,
        _: u32,
        _: *const GUID,
        _: *const TF_PRESERVEDKEY,
        _: &PCWSTR,
        _: u32,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn UnpreserveKey(&self, _: *const GUID, _: *const TF_PRESERVEDKEY) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn SetPreservedKeyDescription(&self, _: *const GUID, _: &PCWSTR, _: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn GetPreservedKeyDescription(&self, _: *const GUID) -> Result<BSTR> {
        Err(E_NOTIMPL.into())
    }
    fn SimulatePreservedKey(&self, _: Ref<ITfContext>, _: *const GUID) -> Result<BOOL> {
        Err(E_NOTIMPL.into())
    }
}

struct Rig {
    fields: Rc<Fields>,
    thread: ITfThreadMgr,
    tip: ITfTextInputProcessorEx,
    keys: ITfKeyEventSink,
    state: Rc<State>,
    button: ITfLangBarItemButton,
    dir: std::path::PathBuf,
}

impl Rig {
    fn new(test: &str) -> Result<Self> {
        let name = format!("juling-mode-{}-{test}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        std::fs::create_dir(&dir).unwrap();
        let fields = Rc::new(Fields::default());
        let (keys, state) = Tip::test_keys(0);
        state.engine.replace(Runtime::new(dir.clone()));
        Ok(Self {
            thread: Thread(fields.clone()).into(),
            fields,
            tip: keys.cast()?,
            keys,
            button: Menu::new(state.clone()).into(),
            state,
            dir,
        })
    }

    fn activate(&self, flags: u32) -> Result<()> {
        unsafe { self.tip.ActivateEx(&self.thread, CLIENT, flags) }
    }

    /// 對外的值必須和句翎自己語言列上的字一致。
    #[track_caller]
    fn check(&self, label: &str) {
        assert_eq!(unsafe { self.button.GetText() }.unwrap(), label);
        let native = if label.starts_with('英') { 0 } else { NATIVE };
        let full = if label.ends_with('全') { FULL } else { 0 };
        assert_eq!(self.outside(), (Some(1), Some(native | full)), "{label}");
    }

    fn outside(&self) -> (Option<i32>, Option<i32>) {
        (
            self.fields.get(GUID_COMPARTMENT_KEYBOARD_OPENCLOSE),
            self.fields
                .get(GUID_COMPARTMENT_KEYBOARD_INPUTMODE_CONVERSION),
        )
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn every_switch_keeps_the_published_mode_equal_to_the_language_bar() -> Result<()> {
    let rig = Rig::new("switch")?;
    rig.activate(0)?;
    rig.check("繁全");
    let menu = |id| unsafe { rig.button.OnMenuSelect(id) };
    menu(3)?;
    rig.check("英全");
    menu(5)?;
    rig.check("英半");
    menu(3)?;
    rig.check("繁半");
    rig.state.toggle_width();
    rig.check("繁全");
    let writes = rig.fields.writes.get();
    menu(1)?;
    rig.check("簡全");
    rig.state.update_icon();
    unsafe {
        rig.keys.OnSetFocus(false)?;
        rig.keys.OnSetFocus(true)?;
    }
    assert_eq!(rig.fields.writes.get(), writes, "值沒變不應重寫");
    rig.state.change_language();
    rig.check("英全");
    assert_eq!(rig.fields.writes.get(), writes + 1);
    Ok(())
}

#[test]
fn returning_focus_restores_a_mode_changed_by_another_program() -> Result<()> {
    let rig = Rig::new("focus")?;
    rig.activate(0)?;
    rig.fields.set(GUID_COMPARTMENT_KEYBOARD_OPENCLOSE, 0);
    rig.fields
        .set(GUID_COMPARTMENT_KEYBOARD_INPUTMODE_CONVERSION, 0);
    unsafe { rig.keys.OnSetFocus(true)? };
    rig.check("繁全");
    Ok(())
}

#[test]
fn secure_and_inactive_states_never_write() -> Result<()> {
    let rig = Rig::new("secure")?;
    rig.state.update_icon();
    assert_eq!(rig.outside(), (None, None));
    rig.activate(TF_TMF_SECUREMODE)?;
    rig.state.change_language();
    unsafe { rig.keys.OnSetFocus(true)? };
    assert_eq!(rig.outside(), (None, None));
    unsafe { rig.tip.Deactivate()? };
    rig.activate(0)?;
    rig.check("英全");
    unsafe { rig.tip.Deactivate()? };
    let writes = rig.fields.writes.get();
    rig.state.change_language();
    assert_eq!(rig.fields.writes.get(), writes);
    rig.activate(0)?;
    rig.check("繁全");
    unsafe { rig.tip.Deactivate() }
}

#[implement(ITfLangBarItemSink)]
struct Bar;

impl ITfLangBarItemSink_Impl for Bar_Impl {
    fn OnUpdate(&self, _: u32) -> Result<()> {
        Ok(())
    }
}

#[test]
fn a_rejected_write_is_retried_once_on_the_next_key() -> Result<()> {
    let rig = Rig::new("retry")?;
    let bar: ITfLangBarItemSink = Bar.into();
    unsafe {
        rig.button
            .cast::<ITfSource>()?
            .AdviseSink(&ITfLangBarItemSink::IID, &bar)?;
    }
    rig.fields.fail.set(true);
    rig.activate(0)?;
    assert_eq!(rig.outside(), (None, None));
    rig.fields.fail.set(false);
    let key = || unsafe { rig.keys.OnTestKeyDown(None, WPARAM(65), LPARAM(0)) };
    assert!(!key()?.as_bool());
    rig.check("繁全");
    let writes = rig.fields.writes.get();
    assert!(!key()?.as_bool());
    assert_eq!(rig.fields.writes.get(), writes);
    Ok(())
}
