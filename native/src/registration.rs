use super::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::UI::Input::KeyboardAndMouse::HKL;

const CATEGORIES: &[GUID] = &[
    GUID_TFCAT_TIP_KEYBOARD,
    GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
    GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
];

pub(crate) unsafe fn installed_path(name: &str) -> Result<Vec<u16>> {
    let mut module = HMODULE::default();
    GetModuleHandleExW(
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
        PCWSTR(DllRegisterServer as *const () as *const u16),
        &mut module,
    )?;
    let mut buf = vec![0; 32768];
    let n = GetModuleFileNameW(Some(module), &mut buf) as usize;
    if n == 0 || n == buf.len() {
        return Err(Error::from_thread());
    }
    buf.truncate(n);
    let slash = buf.iter().rposition(|c| *c == 92).ok_or(E_FAIL)?;
    buf.truncate(slash + 1);
    buf.extend(name.encode_utf16());
    Ok(buf)
}

unsafe fn configure(install: bool) -> Result<()> {
    let profiles: ITfInputProcessorProfileMgr =
        CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
    let categories: ITfCategoryMgr =
        CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)?;
    if install {
        let name: Vec<u16> = DISPLAY_NAME.encode_utf16().collect();
        profiles.RegisterProfile(
            &CLASS,
            LANG,
            &PROFILE,
            &name,
            &installed_path("JuLingProfile.ico")?,
            0,
            HKL::default(),
            0,
            false, // Only juling-enable opts the desktop user in after an interactive install.
            0,
        )?;
        for cat in CATEGORIES {
            if let Err(err) = categories.RegisterCategory(&CLASS, cat, &CLASS) {
                let _ = configure(false);
                return Err(err);
            }
        }
    } else {
        for cat in CATEGORIES {
            let _ = categories.UnregisterCategory(&CLASS, cat, &CLASS);
        }
        profiles.UnregisterProfile(&CLASS, LANG, &PROFILE, 0)?;
    }
    Ok(())
}

unsafe fn register(install: bool) -> HRESULT {
    let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    if hr.is_err() && hr != RPC_E_CHANGED_MODE {
        return hr;
    }
    let result = configure(install);
    if hr.is_ok() {
        CoUninitialize();
    }
    result.into()
}

#[no_mangle]
unsafe extern "system" fn DllRegisterServer() -> HRESULT {
    register(true)
}

#[no_mangle]
unsafe extern "system" fn DllUnregisterServer() -> HRESULT {
    register(false)
}
