use std::{ffi::c_void, path::PathBuf};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{Com::*, LibraryLoader::*},
        UI::TextServices::*,
    },
};

fn main() -> Result<()> {
    let base =
        PathBuf::from(std::env::var_os("JULING_TEST_DIR").expect("isolated test folder required"));
    assert!(base.is_absolute() && !base.exists());
    std::fs::create_dir_all(&base).unwrap();
    std::env::set_var("APPDATA", &base);
    let class = GUID::from_u128(0x19fdaa14_4076_4630_b428_ffe91a041ac3);
    let prior = GUID::from_u128(0x42eca834_94c9_4ffe_801b_1a8cb4046c6c);
    let legacy = GUID::from_u128(0x8bf77cca_4f46_4b48_a3af_28a42a7df711);
    let dll = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("juling_tip.dll");
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let module = LoadLibraryW(&HSTRING::from(dll.as_os_str()))?;
        for name in [s!("DllRegisterServer"), s!("DllUnregisterServer")] {
            assert!(GetProcAddress(module, name).is_some());
        }
        type GetClass =
            unsafe extern "system" fn(*const GUID, *const GUID, *mut *mut c_void) -> HRESULT;
        type Unload = unsafe extern "system" fn() -> HRESULT;
        // Keep the actual previous factory alive through the new TSF session.
        let mut previous = None;
        if let Some(path) = std::env::var_os("JULING_LEGACY_DLL") {
            let old = LoadLibraryW(&HSTRING::from(path.as_os_str()))?;
            let get_old: GetClass =
                std::mem::transmute(GetProcAddress(old, s!("DllGetClassObject")).unwrap());
            let mut raw = std::ptr::null_mut();
            assert_eq!(
                get_old(&class, &IClassFactory::IID, &mut raw),
                CLASS_E_CLASSNOTAVAILABLE
            );
            let hr = get_old(&prior, &IClassFactory::IID, &mut raw);
            if hr == CLASS_E_CLASSNOTAVAILABLE {
                get_old(&legacy, &IClassFactory::IID, &mut raw).ok()?;
            } else {
                hr.ok()?;
            }
            previous = Some((old, IClassFactory::from_raw(raw)));
        }
        let create: GetClass =
            std::mem::transmute(GetProcAddress(module, s!("DllGetClassObject")).unwrap());
        let unload: Unload =
            std::mem::transmute(GetProcAddress(module, s!("DllCanUnloadNow")).unwrap());
        assert_eq!(unload(), S_OK);
        let tm: ITfThreadMgr = CoCreateInstance(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER)?;
        let mut client = 0;
        tm.cast::<ITfThreadMgrEx>()?
            .ActivateEx(&mut client, TF_TMAE_NOACTIVATETIP)
            .expect("activate private TSF manager");
        for (cycle, requested) in [class, prior, legacy, class].into_iter().enumerate() {
            let mut raw = std::ptr::null_mut();
            create(&requested, &IClassFactory::IID, &mut raw).ok()?;
            let factory = IClassFactory::from_raw(raw);
            let tip: ITfTextInputProcessor = factory.CreateInstance(None)?;
            let _: ITfTextInputProcessorEx = tip.cast()?;
            let keys: ITfKeyEventSink = tip.cast()?;
            let _: ITfThreadMgrEventSink = tip.cast()?;
            if cycle == 0 {
                let document = tm.CreateDocumentMgr()?;
                let mut context = None;
                let mut cookie = 0;
                document.CreateContext(client, 0, None, &mut context, &mut cookie)?;
                let ctx = context.unwrap();
                document.Push(&ctx)?;
                assert!(keys.OnTestKeyDown(&ctx, WPARAM(0xba), LPARAM(0))?.as_bool());
                assert!(!keys.OnTestKeyDown(&ctx, WPARAM(13), LPARAM(0))?.as_bool());
                let chinese = || keys.OnTestKeyDown(&ctx, WPARAM(0x41), LPARAM(0));
                for shift in [WPARAM(16), WPARAM(160), WPARAM(161)] {
                    assert!(keys.OnTestKeyDown(&ctx, shift, LPARAM(0))?.as_bool());
                    assert!(keys.OnKeyDown(&ctx, shift, LPARAM(0))?.as_bool());
                    assert!(keys.OnTestKeyUp(&ctx, shift, LPARAM(0))?.as_bool());
                    assert!(keys.OnKeyUp(&ctx, shift, LPARAM(0))?.as_bool());
                    assert!(!keys.OnKeyUp(&ctx, shift, LPARAM(0))?.as_bool());
                    assert!(!chinese()?.as_bool());
                    assert!(keys.OnKeyDown(&ctx, shift, LPARAM(0))?.as_bool());
                    assert!(keys.OnKeyUp(&ctx, shift, LPARAM(0))?.as_bool());
                    assert!(chinese()?.as_bool());
                    assert!(keys.OnKeyDown(&ctx, shift, LPARAM(0))?.as_bool());
                    assert!(!keys.OnTestKeyDown(&ctx, WPARAM(17), LPARAM(0))?.as_bool());
                    assert!(!keys.OnTestKeyUp(&ctx, shift, LPARAM(0))?.as_bool());
                    assert!(chinese()?.as_bool());
                    assert!(keys.OnKeyDown(&ctx, shift, LPARAM(0))?.as_bool());
                    keys.OnSetFocus(false)?;
                    assert!(!keys.OnKeyUp(&ctx, shift, LPARAM(0))?.as_bool());
                }
                keys.OnSetFocus(false)?;
                document.Pop(TF_POPF_ALL)?;
            }
            assert_eq!(unload(), S_FALSE);
        }
        tm.Deactivate().expect("deactivate private TSF manager");
        drop(tm);
        assert_eq!(unload(), S_OK);
        FreeLibrary(module)?;
        if let Some((old, factory)) = previous {
            drop(factory);
            FreeLibrary(old)?;
            println!("Previous factory remained loaded throughout the new TSF session");
        }
        CoUninitialize();
    }
    println!(
        "{}-bit COM factory, TSF document, key filtering and unload OK",
        usize::BITS
    );
    Ok(())
}
