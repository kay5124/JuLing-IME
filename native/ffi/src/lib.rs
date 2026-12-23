//! 句翎引擎的 C ABI。
//!
//! # Safety
//! 所有 `extern "C"` 函式皆遵循 `include/juling_ffi.h` 指標與生命週期契約：
//! 傳入指標須為空或有效且對齊之實例／NUL 結尾 UTF-8 字串；回傳之所有權指標須以對應 `*_free` 函式釋放。
#![allow(clippy::missing_safety_doc)]

use juling_engine::library::Entry;
pub use juling_engine::{
    library::{ImportPlan as JuLingImportPlan, Library as JuLingLibrary},
    Engine as JuLingEngine,
};
use std::{
    ffi::{c_char, CStr, CString},
    path::PathBuf,
    ptr,
};

fn owned(text: impl Into<Vec<u8>>) -> *mut c_char {
    CString::new(text).map_or(ptr::null_mut(), CString::into_raw)
}

unsafe fn input<'a>(p: *const c_char) -> Result<&'a str, String> {
    if p.is_null() {
        return Err("缺少字串參數".into());
    }
    CStr::from_ptr(p)
        .to_str()
        .map_err(|_| "字串不是有效的 UTF-8".into())
}

unsafe fn path(p: *const c_char) -> Result<PathBuf, String> {
    let s = input(p)?;
    if s.is_empty() {
        return Err("缺少檔案路徑".into());
    }
    Ok(PathBuf::from(s))
}

unsafe fn indices_slice<'a>(p: *const usize, n: usize) -> Result<&'a [usize], String> {
    if n == 0 {
        return Ok(&[]);
    }
    if p.is_null() || n > isize::MAX as usize / std::mem::size_of::<usize>() {
        return Err("索引清單無效".into());
    }
    Ok(std::slice::from_raw_parts(p, n))
}

unsafe fn report<T: Default>(
    err: *mut *mut c_char,
    action: impl FnOnce() -> Result<T, String>,
) -> T {
    if !err.is_null() {
        err.write(ptr::null_mut())
    }
    match action() {
        Ok(result) => result,
        Err(message) => {
            if !err.is_null() {
                err.write(owned(message.replace('\0', "�")))
            }
            T::default()
        }
    }
}

fn categories_json(categories: Vec<String>) -> String {
    let mut json = String::from("[");
    for (i, s) in categories.iter().enumerate() {
        if i > 0 {
            json.push(',')
        }
        json.push('"');
        for c in s.chars() {
            match c {
                '"' => json.push_str("\\\""),
                '\\' => json.push_str("\\\\"),
                '\0'..='\x1f' => json.push_str(&format!("\\u{:04x}", c as u32)),
                _ => json.push(c),
            }
        }
        json.push('"');
    }
    json.push(']');
    json
}

#[repr(C)]
pub struct JuLingPreedit {
    pub text: *mut c_char,
    pub start: usize,
    pub end: usize,
}

#[repr(C)]
pub struct JuLingPrefs {
    pub simplified: bool,
    pub full_width: bool,
    pub auto_select: bool,
    pub mixed_input: bool,
    pub prediction: bool,
    pub horizontal: bool,
    pub memory_enabled: bool,
}

#[repr(C)]
pub struct JuLingPhraseEntry {
    pub code: *mut c_char,
    pub title: *mut c_char,
    pub text: *mut c_char,
    pub category: *mut c_char,
    pub starred: bool,
}

static VERSION_CSTR: &[u8] = concat!(env!("CARGO_PKG_VERSION"), "\0").as_bytes();

#[no_mangle]
pub unsafe extern "C" fn juling_string_free(ptr: *mut c_char) {
    if !ptr.is_null() {
        drop(CString::from_raw(ptr));
    }
}

#[no_mangle]
pub unsafe extern "C" fn juling_preedit_free(preedit: *mut JuLingPreedit) {
    if let Some(p) = preedit.as_mut() {
        juling_string_free(p.text);
        p.text = ptr::null_mut();
        p.start = 0;
        p.end = 0;
    }
}

#[no_mangle]
pub unsafe extern "C" fn juling_phrase_entry_free(entry: *mut JuLingPhraseEntry) {
    if let Some(e) = entry.as_mut() {
        juling_string_free(e.code);
        juling_string_free(e.title);
        juling_string_free(e.text);
        juling_string_free(e.category);
        e.code = ptr::null_mut();
        e.title = ptr::null_mut();
        e.text = ptr::null_mut();
        e.category = ptr::null_mut();
        e.starred = false;
    }
}

#[no_mangle]
pub extern "C" fn juling_version() -> *const c_char {
    VERSION_CSTR.as_ptr().cast()
}

#[no_mangle]
pub extern "C" fn juling_is_zhuyin_tone_pair(previous_vk: u16, next_vk: u16) -> bool {
    juling_engine::is_zhuyin_tone_pair(previous_vk, next_vk)
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_new(dir_utf8: *const c_char) -> *mut JuLingEngine {
    path(dir_utf8).map_or(ptr::null_mut(), |dir| {
        Box::into_raw(Box::new(JuLingEngine::new(dir)))
    })
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_free(engine: *mut JuLingEngine) {
    if !engine.is_null() {
        drop(Box::from_raw(engine));
    }
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_start_memory_writer(engine: *mut JuLingEngine) {
    if let Some(e) = engine.as_mut() {
        e.start_memory_writer()
    }
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_set_private(engine: *mut JuLingEngine, private: bool) {
    if let Some(e) = engine.as_mut() {
        e.set_private(private)
    }
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_wants(
    engine: *const JuLingEngine,
    vk: u16,
    shift: bool,
    ctrl: bool,
) -> bool {
    engine.as_ref().is_some_and(|e| e.wants(vk, shift, ctrl))
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_can_switch_language(engine: *const JuLingEngine) -> bool {
    engine
        .as_ref()
        .is_some_and(JuLingEngine::can_switch_language)
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_press(
    engine: *mut JuLingEngine,
    vk: u16,
    shift: bool,
    ctrl: bool,
) -> *mut c_char {
    engine
        .as_mut()
        .and_then(|e| e.press(vk, shift, ctrl))
        .map_or(ptr::null_mut(), owned)
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_clear(engine: *mut JuLingEngine) {
    if let Some(e) = engine.as_mut() {
        e.clear()
    }
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_view(engine: *const JuLingEngine) -> *mut c_char {
    engine.as_ref().map_or(ptr::null_mut(), |e| owned(e.view()))
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_popup_text(
    engine: *const JuLingEngine,
    inline_mode: bool,
) -> *mut c_char {
    engine
        .as_ref()
        .map_or(ptr::null_mut(), |e| owned(e.popup_text(inline_mode)))
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_preedit(
    engine: *const JuLingEngine,
    out: *mut JuLingPreedit,
) -> bool {
    if out.is_null() {
        return false;
    }
    let Some(p) = engine.as_ref().and_then(JuLingEngine::preedit) else {
        return false;
    };
    let text = owned(p.text);
    out.write(JuLingPreedit {
        text,
        start: p.start,
        end: p.end,
    });
    !text.is_null()
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_refresh_mode(engine: *mut JuLingEngine) {
    if let Some(e) = engine.as_mut() {
        e.refresh_mode()
    }
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_simplified(engine: *const JuLingEngine) -> bool {
    engine.as_ref().is_some_and(JuLingEngine::simplified)
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_full_width(engine: *const JuLingEngine) -> bool {
    engine.as_ref().is_some_and(JuLingEngine::full_width)
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_auto_select(engine: *const JuLingEngine) -> bool {
    engine.as_ref().is_some_and(JuLingEngine::auto_select)
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_mixed_input(engine: *const JuLingEngine) -> bool {
    engine.as_ref().is_some_and(JuLingEngine::mixed_input)
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_prediction(engine: *const JuLingEngine) -> bool {
    engine.as_ref().is_some_and(JuLingEngine::prediction)
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_horizontal(engine: *const JuLingEngine) -> bool {
    engine.as_ref().is_some_and(JuLingEngine::horizontal)
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_memory_enabled(engine: *const JuLingEngine) -> bool {
    engine.as_ref().is_some_and(JuLingEngine::memory_enabled)
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_english_segment(engine: *const JuLingEngine) -> bool {
    engine.as_ref().is_some_and(JuLingEngine::english_segment)
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_width_label(engine: *const JuLingEngine) -> *mut c_char {
    engine
        .as_ref()
        .map_or(ptr::null_mut(), |e| owned(e.width_label()))
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_toggle(engine: *mut JuLingEngine) {
    if let Some(e) = engine.as_mut() {
        e.toggle()
    }
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_toggle_width(engine: *mut JuLingEngine) {
    if let Some(e) = engine.as_mut() {
        e.toggle_width()
    }
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_toggle_auto_select(engine: *mut JuLingEngine) {
    if let Some(e) = engine.as_mut() {
        e.toggle_auto_select()
    }
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_toggle_mixed_input(engine: *mut JuLingEngine) {
    if let Some(e) = engine.as_mut() {
        e.toggle_mixed_input()
    }
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_toggle_prediction(engine: *mut JuLingEngine) {
    if let Some(e) = engine.as_mut() {
        e.toggle_prediction()
    }
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_toggle_horizontal(engine: *mut JuLingEngine) {
    if let Some(e) = engine.as_mut() {
        e.toggle_horizontal()
    }
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_toggle_memory(engine: *mut JuLingEngine) {
    if let Some(e) = engine.as_mut() {
        e.toggle_memory()
    }
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_clear_memory(engine: *mut JuLingEngine) {
    if let Some(e) = engine.as_mut() {
        e.clear_memory()
    }
}

#[no_mangle]
pub unsafe extern "C" fn juling_prefs_read(
    dir_utf8: *const c_char,
    out: *mut JuLingPrefs,
    err_out: *mut *mut c_char,
) -> bool {
    report(err_out, || {
        if out.is_null() {
            return Err("缺少偏好輸出位置".into());
        }
        let dir = path(dir_utf8)?;
        out.write(JuLingPrefs {
            simplified: juling_engine::read_mode(&dir).map_err(|e| e.to_string())?,
            full_width: juling_engine::read_full_width(&dir).map_err(|e| e.to_string())?,
            auto_select: juling_engine::read_auto_select(&dir).map_err(|e| e.to_string())?,
            mixed_input: juling_engine::read_mixed_input(&dir).map_err(|e| e.to_string())?,
            prediction: juling_engine::read_prediction(&dir).map_err(|e| e.to_string())?,
            horizontal: juling_engine::read_horizontal(&dir).map_err(|e| e.to_string())?,
            memory_enabled: juling_engine::read_memory(&dir).map_err(|e| e.to_string())?,
        });
        Ok(true)
    })
}

#[no_mangle]
pub unsafe extern "C" fn juling_prefs_save_simplified(
    dir_utf8: *const c_char,
    value: bool,
    err_out: *mut *mut c_char,
) -> bool {
    report(err_out, || {
        juling_engine::save_mode(&path(dir_utf8)?, value).map_err(|e| e.to_string())?;
        Ok(true)
    })
}

#[no_mangle]
pub unsafe extern "C" fn juling_prefs_save_full_width(
    dir_utf8: *const c_char,
    value: bool,
    err_out: *mut *mut c_char,
) -> bool {
    report(err_out, || {
        juling_engine::save_full_width(&path(dir_utf8)?, value).map_err(|e| e.to_string())?;
        Ok(true)
    })
}

#[no_mangle]
pub unsafe extern "C" fn juling_prefs_save_auto_select(
    dir_utf8: *const c_char,
    value: bool,
    err_out: *mut *mut c_char,
) -> bool {
    report(err_out, || {
        juling_engine::save_auto_select(&path(dir_utf8)?, value).map_err(|e| e.to_string())?;
        Ok(true)
    })
}

#[no_mangle]
pub unsafe extern "C" fn juling_prefs_save_mixed_input(
    dir_utf8: *const c_char,
    value: bool,
    err_out: *mut *mut c_char,
) -> bool {
    report(err_out, || {
        juling_engine::save_mixed_input(&path(dir_utf8)?, value).map_err(|e| e.to_string())?;
        Ok(true)
    })
}

#[no_mangle]
pub unsafe extern "C" fn juling_prefs_save_prediction(
    dir_utf8: *const c_char,
    value: bool,
    err_out: *mut *mut c_char,
) -> bool {
    report(err_out, || {
        juling_engine::save_prediction(&path(dir_utf8)?, value).map_err(|e| e.to_string())?;
        Ok(true)
    })
}

#[no_mangle]
pub unsafe extern "C" fn juling_prefs_save_horizontal(
    dir_utf8: *const c_char,
    value: bool,
    err_out: *mut *mut c_char,
) -> bool {
    report(err_out, || {
        juling_engine::save_horizontal(&path(dir_utf8)?, value).map_err(|e| e.to_string())?;
        Ok(true)
    })
}

#[no_mangle]
pub unsafe extern "C" fn juling_prefs_save_memory(
    dir_utf8: *const c_char,
    value: bool,
    err_out: *mut *mut c_char,
) -> bool {
    report(err_out, || {
        juling_engine::save_memory(&path(dir_utf8)?, value).map_err(|e| e.to_string())?;
        Ok(true)
    })
}

#[no_mangle]
pub unsafe extern "C" fn juling_prefs_clear_memory(
    dir_utf8: *const c_char,
    err_out: *mut *mut c_char,
) -> bool {
    report(err_out, || {
        juling_engine::clear_memory(&path(dir_utf8)?).map_err(|e| e.to_string())?;
        Ok(true)
    })
}

#[no_mangle]
pub unsafe extern "C" fn juling_library_open(
    dir_utf8: *const c_char,
    err_out: *mut *mut c_char,
) -> *mut JuLingLibrary {
    report(err_out, || {
        Ok(Box::into_raw(Box::new(JuLingLibrary::open_at(path(
            dir_utf8,
        )?)?)))
    })
}

#[no_mangle]
pub unsafe extern "C" fn juling_library_free(lib: *mut JuLingLibrary) {
    if !lib.is_null() {
        drop(Box::from_raw(lib));
    }
}

#[no_mangle]
pub unsafe extern "C" fn juling_library_count(lib: *const JuLingLibrary) -> usize {
    lib.as_ref().map_or(0, |l| l.entries().len())
}

#[no_mangle]
pub unsafe extern "C" fn juling_library_entry_at(
    lib: *const JuLingLibrary,
    index: usize,
    out: *mut JuLingPhraseEntry,
) -> bool {
    if out.is_null() {
        return false;
    }
    let Some(l) = lib.as_ref() else { return false };
    let Some(e) = l.entries().get(index) else {
        return false;
    };
    out.write(JuLingPhraseEntry {
        code: owned(e.code.as_str()),
        title: owned(e.title.as_str()),
        text: owned(e.text.as_str()),
        category: owned(l.category(index)),
        starred: l.starred(index),
    });
    true
}

#[no_mangle]
pub unsafe extern "C" fn juling_library_categories_json(lib: *const JuLingLibrary) -> *mut c_char {
    lib.as_ref()
        .map_or(ptr::null_mut(), |l| owned(categories_json(l.categories())))
}

#[no_mangle]
pub unsafe extern "C" fn juling_library_suggest_code(lib: *const JuLingLibrary) -> *mut c_char {
    lib.as_ref()
        .map_or(ptr::null_mut(), |l| owned(l.suggest_code()))
}

#[no_mangle]
pub unsafe extern "C" fn juling_library_save(
    lib: *mut JuLingLibrary,
    index_or_neg1: i64,
    code_utf8: *const c_char,
    title_utf8: *const c_char,
    text_utf8: *const c_char,
    category_utf8: *const c_char,
    starred: bool,
    saved_index_out: *mut usize,
    err_out: *mut *mut c_char,
) -> bool {
    report(err_out, || {
        if saved_index_out.is_null() {
            return Err("缺少索引輸出位置".into());
        }
        let index = match index_or_neg1 {
            -1 => None,
            i => Some(usize::try_from(i).map_err(|_| "話術索引無效")?),
        };
        let entry = Entry {
            code: input(code_utf8)?.into(),
            title: input(title_utf8)?.into(),
            text: input(text_utf8)?.into(),
        };
        let saved = lib.as_mut().ok_or("缺少話術庫")?.save_organized(
            index,
            entry,
            input(category_utf8)?,
            starred,
        )?;
        saved_index_out.write(saved);
        Ok(true)
    })
}

#[no_mangle]
pub unsafe extern "C" fn juling_library_delete_many(
    lib: *mut JuLingLibrary,
    indices: *const usize,
    count: usize,
    err_out: *mut *mut c_char,
) -> bool {
    report(err_out, || {
        lib.as_mut()
            .ok_or("缺少話術庫")?
            .delete_many(indices_slice(indices, count)?)?;
        Ok(true)
    })
}

#[no_mangle]
pub unsafe extern "C" fn juling_library_organize(
    lib: *mut JuLingLibrary,
    indices: *const usize,
    count: usize,
    category_nullable: *const c_char,
    starred_tri: i8,
    err_out: *mut *mut c_char,
) -> bool {
    report(err_out, || {
        let category = if category_nullable.is_null() {
            None
        } else {
            Some(input(category_nullable)?)
        };
        let starred = match starred_tri {
            -1 => None,
            0 => Some(false),
            1 => Some(true),
            _ => return Err("星號設定無效".into()),
        };
        lib.as_mut().ok_or("缺少話術庫")?.organize(
            indices_slice(indices, count)?,
            category,
            starred,
        )?;
        Ok(true)
    })
}

#[no_mangle]
pub unsafe extern "C" fn juling_library_export(
    lib: *const JuLingLibrary,
    path_utf8: *const c_char,
    indices: *const usize,
    count: usize,
    exported_count_out: *mut usize,
    err_out: *mut *mut c_char,
) -> bool {
    report(err_out, || {
        if exported_count_out.is_null() {
            return Err("缺少匯出數量位置".into());
        }
        let n = lib
            .as_ref()
            .ok_or("缺少話術庫")?
            .export(&path(path_utf8)?, indices_slice(indices, count)?)?;
        exported_count_out.write(n);
        Ok(true)
    })
}

#[no_mangle]
pub unsafe extern "C" fn juling_library_preview_import(
    lib: *const JuLingLibrary,
    path_utf8: *const c_char,
    added_out: *mut usize,
    skipped_out: *mut usize,
    err_out: *mut *mut c_char,
) -> *mut JuLingImportPlan {
    report(err_out, || {
        if added_out.is_null() || skipped_out.is_null() {
            return Err("缺少匯入數量位置".into());
        }
        let p = lib
            .as_ref()
            .ok_or("缺少話術庫")?
            .preview_import(&path(path_utf8)?)?;
        added_out.write(p.added);
        skipped_out.write(p.skipped);
        Ok(Box::into_raw(Box::new(p)))
    })
}

#[no_mangle]
pub unsafe extern "C" fn juling_library_apply_import(
    lib: *mut JuLingLibrary,
    plan: *mut JuLingImportPlan,
    err_out: *mut *mut c_char,
) -> bool {
    report(err_out, || {
        if plan.is_null() {
            return Err("缺少匯入預覽".into());
        }
        let plan = Box::from_raw(plan);
        lib.as_mut().ok_or("缺少話術庫")?.apply_import(*plan)?;
        Ok(true)
    })
}

#[no_mangle]
pub unsafe extern "C" fn juling_import_plan_free(plan: *mut JuLingImportPlan) {
    if !plan.is_null() {
        drop(Box::from_raw(plan));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, ffi::CStr, fs, path::PathBuf};

    struct Temp(PathBuf, CString);
    impl Temp {
        fn new(name: &str) -> Self {
            let path = env::temp_dir().join(format!("juling-ffi-{}-{name}", std::process::id()));
            fs::create_dir(&path).unwrap();
            let dir = CString::new(path.to_str().unwrap()).unwrap();
            Self(path, dir)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    unsafe fn take(p: *mut c_char) -> String {
        assert!(!p.is_null());
        CString::from_raw(p).into_string().unwrap()
    }

    #[test]
    fn composition_selection_and_mode() {
        let tmp = Temp::new("compose");
        unsafe {
            let e = juling_engine_new(tmp.1.as_ptr());
            assert!(!e.is_null());
            juling_engine_start_memory_writer(e);
            for vk in [53, 74, 191, 32, 69, 74, 73, 54] {
                assert!(juling_engine_wants(e, vk, false, false));
                assert!(juling_engine_press(e, vk, false, false).is_null());
            }
            juling_engine_toggle(e);
            assert!(juling_engine_simplified(e));
            let mut p = std::mem::MaybeUninit::uninit();
            assert!(juling_engine_preedit(e, p.as_mut_ptr()));
            let mut p = p.assume_init();
            assert_eq!(CStr::from_ptr(p.text).to_str().unwrap(), "中國");
            assert_eq!((p.start, p.end), (2, 2));
            juling_preedit_free(&mut p);
            assert!(juling_engine_press(e, 40, false, false).is_null());
            let popup = take(juling_engine_popup_text(e, true));
            let idx = popup.lines().position(|l| l.ends_with('國')).unwrap();
            assert!(juling_engine_press(e, 49 + idx as u16, false, false).is_null());
            assert_eq!(take(juling_engine_view(e)), "中國");
            let committed = take(juling_engine_press(e, 13, false, false));
            assert_eq!(committed, if cfg!(windows) { "中国" } else { "中國" });
            assert!(juling_engine_can_switch_language(e));
            juling_engine_free(e);
        }
    }

    #[test]
    fn preferences_round_trip() {
        let t = Temp::new("prefs");
        let d = t.1.as_ptr();
        unsafe {
            let mut err = ptr::null_mut();
            assert!(juling_prefs_save_simplified(d, true, &mut err));
            assert!(juling_prefs_save_full_width(d, true, &mut err));
            assert!(juling_prefs_save_auto_select(d, false, &mut err));
            assert!(juling_prefs_save_mixed_input(d, false, &mut err));
            assert!(juling_prefs_save_prediction(d, false, &mut err));
            assert!(juling_prefs_save_horizontal(d, true, &mut err));
            assert!(juling_prefs_save_memory(d, false, &mut err));
            assert!(juling_prefs_clear_memory(d, &mut err));
            let mut p = std::mem::MaybeUninit::uninit();
            assert!(juling_prefs_read(d, p.as_mut_ptr(), &mut err));
            let p = p.assume_init();
            assert!(p.simplified && p.full_width && p.horizontal);
            assert!(!p.auto_select && !p.mixed_input && !p.prediction && !p.memory_enabled);
            assert!(err.is_null());
            assert_eq!(fs::read_to_string(t.0.join("width.txt")).unwrap(), "full");
            fs::write(t.0.join("width.txt"), "?").unwrap();
            assert!(!juling_prefs_read(
                d,
                std::mem::MaybeUninit::uninit().as_mut_ptr(),
                &mut err
            ));
            assert!(!take(err).is_empty());
        }
    }

    #[test]
    fn library_round_trip() {
        let t = Temp::new("library");
        let path = CString::new(t.0.join("export.txt").to_str().unwrap()).unwrap();
        unsafe {
            let mut err = ptr::null_mut();
            let l = juling_library_open(t.1.as_ptr(), &mut err);
            assert!(!l.is_null());
            assert_eq!(take(juling_library_suggest_code(l)), "qa");
            let mut i = 0;
            for code in [c"hi", c"bye"] {
                assert!(juling_library_save(
                    l,
                    -1,
                    code.as_ptr(),
                    c"問候".as_ptr(),
                    c"您好".as_ptr(),
                    c"".as_ptr(),
                    false,
                    &mut i,
                    &mut err
                ));
            }
            assert!(juling_library_save(
                l,
                0,
                c"hi".as_ptr(),
                c"招呼".as_ptr(),
                c"早安".as_ptr(),
                c"".as_ptr(),
                false,
                &mut i,
                &mut err
            ));
            let ids = [0, 1];
            assert!(juling_library_organize(
                l,
                ids.as_ptr(),
                2,
                c"分類\"\\".as_ptr(),
                1,
                &mut err
            ));
            assert_eq!(take(juling_library_categories_json(l)), r#"["分類\"\\"]"#);
            let mut e = std::mem::MaybeUninit::uninit();
            assert!(juling_library_entry_at(l, 0, e.as_mut_ptr()));
            let mut e = e.assume_init();
            assert!(e.starred);
            assert_eq!(CStr::from_ptr(e.text), c"早安");
            juling_phrase_entry_free(&mut e);
            let mut n = 0;
            assert!(juling_library_export(
                l,
                path.as_ptr(),
                ptr::null(),
                0,
                &mut n,
                &mut err
            ));
            assert_eq!(n, 2);
            assert!(juling_library_delete_many(l, ids.as_ptr(), 2, &mut err));
            assert_eq!(juling_library_count(l), 0);
            let plan = juling_library_preview_import(l, path.as_ptr(), &mut n, &mut i, &mut err);
            assert_eq!((n, i), (2, 0));
            assert!(juling_library_apply_import(l, plan, &mut err));
            assert_eq!(juling_library_count(l), 2);
            let plan = juling_library_preview_import(l, path.as_ptr(), &mut n, &mut i, &mut err);
            assert!(!plan.is_null());
            assert!(!juling_library_apply_import(
                ptr::null_mut(),
                plan,
                &mut err
            ));
            assert!(!take(err).is_empty());
            juling_library_free(l);
        }
    }

    #[test]
    fn rejects_invalid_arguments() {
        assert_eq!(
            categories_json(vec!["\0\r\n\t\u{1f}\"\\".into()]),
            r#"["\u0000\u000d\u000a\u0009\u001f\"\\"]"#
        );
        unsafe {
            let mut err = ptr::null_mut();
            assert!(juling_engine_new(ptr::null()).is_null());
            assert!(!juling_engine_wants(ptr::null(), 0, false, false));
            assert!(juling_library_open(c"\xff".as_ptr(), &mut err).is_null());
            assert!(take(err).contains("UTF-8"));
            assert!(!juling_prefs_read(
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut()
            ));
            assert!(indices_slice(ptr::null(), 1).is_err());
            assert!(!juling_library_apply_import(
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut()
            ));
            juling_preedit_free(ptr::null_mut());
            juling_phrase_entry_free(ptr::null_mut());
            juling_engine_free(ptr::null_mut());
        }
    }
}
