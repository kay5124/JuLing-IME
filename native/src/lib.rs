#![allow(non_snake_case)]
use std::{
    ffi::c_void,
    sync::atomic::{AtomicUsize, Ordering},
};
use windows::{
    core::*,
    Win32::{Foundation::*, System::Com::*, UI::TextServices::*},
};

mod bridge;
mod edit;
pub use bridge::{serve, serve_with_startup};
mod installed;
mod menu;
mod mode;
mod popup;
mod profile;
mod registration;
mod service;

use profile::{CLASS, DISPLAY_NAME, LANG, PROFILE};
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
    class: GUID,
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
        let tip: ITfTextInputProcessorEx = service::Tip::new(self.class).into();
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
    if *id != CLASS
        && !profile::LEGACY_PROFILES
            .iter()
            .any(|(class, _)| *id == *class)
    {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    let factory: IClassFactory = Factory {
        class: *id,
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
    fn installed_tools_use_the_current_com_registration() {
        assert_eq!(
            unsafe { installed::COM_PATH.to_string().unwrap() },
            format!(r"SOFTWARE\Classes\CLSID\{{{CLASS:?}}}\InprocServer32")
        );
    }

    #[test]
    fn tip_can_be_created_without_registering_windows() -> Result<()> {
        unsafe {
            let mut raw = std::ptr::null_mut();
            assert_eq!(
                DllGetClassObject(&PROFILE, &IClassFactory::IID, &mut raw),
                CLASS_E_CLASSNOTAVAILABLE
            );
            for class in [
                GUID::from_u128(0x19fdaa14_4076_4630_b428_ffe91a041ac3),
                GUID::from_u128(0x42eca834_94c9_4ffe_801b_1a8cb4046c6c),
                GUID::from_u128(0x8bf77cca_4f46_4b48_a3af_28a42a7df711),
            ] {
                DllGetClassObject(&class, &IClassFactory::IID, &mut raw).ok()?;
                let factory = IClassFactory::from_raw(raw);
                let tip: ITfTextInputProcessor = factory.CreateInstance(None)?;
                let _: ITfKeyEventSink = tip.cast()?;
                let _: ITfTextInputProcessorEx = tip.cast()?;
                assert_eq!(DllCanUnloadNow(), S_FALSE);
            }
            Ok(())
        }
    }
}
