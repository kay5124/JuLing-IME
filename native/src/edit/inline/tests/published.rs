use super::*;
use crate::{bridge::Runtime, service::Tip};

const NATIVE: i32 = TF_CONVERSIONMODE_NATIVE as i32;
const FULL: i32 = TF_CONVERSIONMODE_FULLSHAPE as i32;

#[implement(ITfCompartmentEventSink)]
struct Changes(Rc<Cell<usize>>);

impl ITfCompartmentEventSink_Impl for Changes_Impl {
    fn OnChange(&self, _: *const GUID) -> Result<()> {
        self.0.set(self.0.get() + 1);
        Ok(())
    }
}

#[test]
fn real_tsf_publishes_the_mode_of_every_key_and_focus_change() -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let host = open_document()?;
        let result = check_published_mode(&host);
        host.manager.Pop(TF_POPF_ALL)?;
        host.tm.Deactivate()?;
        result?;
    }
    unsafe { CoUninitialize() };
    Ok(())
}

unsafe fn check_published_mode(host: &Host) -> Result<()> {
    let ctx = &host.ctx;
    let (keys, state) = Tip::test_keys(host.client);
    let dir = std::env::temp_dir().join(format!("juling-published-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    state.engine.replace(Runtime::new(dir.clone()));
    state.manager.replace(Some(host.tm.clone()));

    let fields: ITfCompartmentMgr = host.tm.cast()?;
    let conversion = fields.GetCompartment(&GUID_COMPARTMENT_KEYBOARD_INPUTMODE_CONVERSION)?;
    let open = fields.GetCompartment(&GUID_COMPARTMENT_KEYBOARD_OPENCLOSE)?;
    let changes = Rc::new(Cell::new(0));
    let sink: ITfCompartmentEventSink = Changes(changes.clone()).into();
    let mut cookies = vec![];
    for field in [&conversion, &open] {
        let source: ITfSource = field.cast()?;
        let cookie = source.AdviseSink(&ITfCompartmentEventSink::IID, &sink)?;
        cookies.push((source, cookie));
    }
    let outside = || -> Result<(i32, i32)> {
        Ok((
            i32::try_from(&open.GetValue()?)?,
            i32::try_from(&conversion.GetValue()?)?,
        ))
    };
    let tap_shift = |handled| -> Result<()> {
        let shift = WPARAM(160);
        for reply in [
            keys.OnTestKeyDown(ctx, shift, LPARAM(0))?,
            keys.OnKeyDown(ctx, shift, LPARAM(0))?,
            keys.OnTestKeyUp(ctx, shift, LPARAM(0))?,
            keys.OnKeyUp(ctx, shift, LPARAM(0))?,
        ] {
            assert_eq!(reply.as_bool(), handled);
        }
        Ok(())
    };

    keys.OnSetFocus(true)?;
    assert_eq!(outside()?, (1, NATIVE | FULL));
    assert_eq!(changes.get(), 2);
    keys.OnSetFocus(false)?;
    keys.OnSetFocus(true)?;
    for (vk, wanted) in [(65, true), (17, false), (112, false)] {
        let reply = keys.OnTestKeyDown(ctx, WPARAM(vk), LPARAM(0))?;
        assert_eq!(reply.as_bool(), wanted);
    }
    assert_eq!(changes.get(), 2, "值沒變不應再通知");

    tap_shift(true)?;
    assert_eq!(outside()?, (1, FULL));
    state.toggle_width();
    assert_eq!(outside()?, (1, 0));
    tap_shift(true)?;
    assert_eq!(outside()?, (1, NATIVE));
    assert_eq!(changes.get(), 5);

    let disabled = ctx
        .cast::<ITfCompartmentMgr>()?
        .GetCompartment(&GUID_COMPARTMENT_KEYBOARD_DISABLED)?;
    disabled.SetValue(host.client, &1.into())?;
    tap_shift(false)?;
    disabled.SetValue(host.client, &0.into())?;
    assert_eq!(outside()?, (1, NATIVE));
    assert_eq!(changes.get(), 5);

    for vk in [53, 74, 191, 32, 16] {
        state.engine.borrow_mut().press(vk, false, false)?;
    }
    assert!(state.engine.borrow().english_segment());
    state.sync_icon();
    assert_eq!(outside()?, (1, 0));
    keys.OnSetFocus(false)?;
    assert_eq!(outside()?, (1, NATIVE));

    for (source, cookie) in cookies {
        source.UnadviseSink(cookie)?;
    }
    std::fs::remove_dir_all(&dir).unwrap();
    Ok(())
}
