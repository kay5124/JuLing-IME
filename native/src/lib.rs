#![allow(non_snake_case)]
use std::{
    ffi::c_void,
    sync::atomic::{AtomicUsize, Ordering},
};
use windows::{
    core::*,
    Win32::{Foundation::*, System::Com::*, UI::TextServices::*},
};

mod edit;
mod menu;
mod popup;
mod registration;
mod service;

const DISPLAY_NAME: &str = "句翎注音";
const CLASS: GUID = GUID::from_u128(0x8bf77cca_4f46_4b48_a3af_28a42a7df711);
const PROFILE: GUID = GUID::from_u128(0xb187a974_b757_4150_8886_2de4c85c3817);
static LIVE: AtomicUsize = AtomicUsize::new(0);
static LOCKS: AtomicUsize = AtomicUsize::new(0);

struct Lifetime;
impl Lifetime {
    fn new() -> Self {
        LIVE.fetch_add(1, Ordering::Relaxed);
        Self
    }
}
impl Drop for Lifetime {
    fn drop(&mut self) {
        LIVE.fetch_sub(1, Ordering::Release);
    }
}

#[implement(IClassFactory)]
struct Factory {
    _life: Lifetime,
}

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        iid: *const GUID,
        out: *mut *mut c_void,
    ) -> Result<()> {
        if out.is_null() || iid.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe { *out = std::ptr::null_mut() };
        if outer.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let tip: ITfTextInputProcessorEx = service::Tip::new().into();
        unsafe { tip.query(iid, out).ok() }
    }
    fn LockServer(&self, lock: BOOL) -> Result<()> {
        if lock.as_bool() {
            LOCKS.fetch_add(1, Ordering::Relaxed);
        } else {
            let _ = LOCKS.try_update(Ordering::Release, Ordering::Relaxed, |n| n.checked_sub(1));
        }
        Ok(())
    }
}

#[no_mangle]
unsafe extern "system" fn DllGetClassObject(
    id: *const GUID,
    iid: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    if id.is_null() || iid.is_null() || out.is_null() {
        return E_POINTER;
    }
    *out = std::ptr::null_mut();
    if *id != CLASS {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    let factory: IClassFactory = Factory {
        _life: Lifetime::new(),
    }
    .into();
    factory.query(iid, out)
}

#[no_mangle]
extern "system" fn DllCanUnloadNow() -> HRESULT {
    if LIVE.load(Ordering::Acquire) == 0 && LOCKS.load(Ordering::Acquire) == 0 {
        S_OK
    } else {
        S_FALSE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tip_can_be_created_without_registering_windows() -> Result<()> {
        unsafe {
            let mut raw = std::ptr::null_mut();
            assert_eq!(
                DllGetClassObject(&PROFILE, &IClassFactory::IID, &mut raw),
                CLASS_E_CLASSNOTAVAILABLE
            );
            DllGetClassObject(&CLASS, &IClassFactory::IID, &mut raw).ok()?;
            let factory = IClassFactory::from_raw(raw);
            let tip: ITfTextInputProcessor = factory.CreateInstance(None)?;
            let _: ITfKeyEventSink = tip.cast()?;
            let _: ITfTextInputProcessorEx = tip.cast()?;
            assert_eq!(DllCanUnloadNow(), S_FALSE);
            Ok(())
        }
    }
}
