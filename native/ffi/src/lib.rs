//! C FFI 契約骨架（由包 1 完整實作與單元測試）。
//!
//! # Safety
//! 所有 `extern "C"` 函式皆遵循 `include/juling_ffi.h` 指標與生命週期契約：
//! 傳入指標須為空或有效且對齊之實例／NUL 結尾 UTF-8 字串；回傳之所有權指標須以對應 `*_free` 函式釋放。
#![allow(clippy::missing_safety_doc)]

use std::ffi::{c_char, CString};
use std::ptr;

pub struct JuLingEngine {
    _inner: juling_engine::Engine,
}

pub struct JuLingLibrary {
    _inner: juling_engine::library::Library,
}

pub struct JuLingImportPlan {
    _inner: juling_engine::library::ImportPlan,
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
pub unsafe extern "C" fn juling_engine_new(_dir_utf8: *const c_char) -> *mut JuLingEngine {
    ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_free(engine: *mut JuLingEngine) {
    if !engine.is_null() {
        drop(Box::from_raw(engine));
    }
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_start_memory_writer(_engine: *mut JuLingEngine) {}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_wants(
    _engine: *const JuLingEngine,
    _vk: u16,
    _shift: bool,
    _ctrl: bool,
) -> bool {
    false
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_can_switch_language(_engine: *const JuLingEngine) -> bool {
    false
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_press(
    _engine: *mut JuLingEngine,
    _vk: u16,
    _shift: bool,
    _ctrl: bool,
) -> *mut c_char {
    ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_clear(_engine: *mut JuLingEngine) {}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_view(_engine: *const JuLingEngine) -> *mut c_char {
    ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_popup_text(
    _engine: *const JuLingEngine,
    _inline_mode: bool,
) -> *mut c_char {
    ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_preedit(
    _engine: *const JuLingEngine,
    _out: *mut JuLingPreedit,
) -> bool {
    false
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_refresh_mode(_engine: *mut JuLingEngine) {}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_simplified(_engine: *const JuLingEngine) -> bool {
    false
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_full_width(_engine: *const JuLingEngine) -> bool {
    false
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_auto_select(_engine: *const JuLingEngine) -> bool {
    false
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_mixed_input(_engine: *const JuLingEngine) -> bool {
    false
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_prediction(_engine: *const JuLingEngine) -> bool {
    false
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_horizontal(_engine: *const JuLingEngine) -> bool {
    false
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_memory_enabled(_engine: *const JuLingEngine) -> bool {
    false
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_english_segment(_engine: *const JuLingEngine) -> bool {
    false
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_width_label(_engine: *const JuLingEngine) -> *mut c_char {
    ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_toggle(_engine: *mut JuLingEngine) {}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_toggle_width(_engine: *mut JuLingEngine) {}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_toggle_auto_select(_engine: *mut JuLingEngine) {}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_toggle_mixed_input(_engine: *mut JuLingEngine) {}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_toggle_prediction(_engine: *mut JuLingEngine) {}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_toggle_horizontal(_engine: *mut JuLingEngine) {}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_toggle_memory(_engine: *mut JuLingEngine) {}

#[no_mangle]
pub unsafe extern "C" fn juling_engine_clear_memory(_engine: *mut JuLingEngine) {}

#[no_mangle]
pub unsafe extern "C" fn juling_prefs_read(
    _dir_utf8: *const c_char,
    _out: *mut JuLingPrefs,
    _err_out: *mut *mut c_char,
) -> bool {
    false
}

#[no_mangle]
pub unsafe extern "C" fn juling_prefs_save_simplified(
    _dir_utf8: *const c_char,
    _value: bool,
    _err_out: *mut *mut c_char,
) -> bool {
    false
}

#[no_mangle]
pub unsafe extern "C" fn juling_prefs_save_full_width(
    _dir_utf8: *const c_char,
    _value: bool,
    _err_out: *mut *mut c_char,
) -> bool {
    false
}

#[no_mangle]
pub unsafe extern "C" fn juling_prefs_save_auto_select(
    _dir_utf8: *const c_char,
    _value: bool,
    _err_out: *mut *mut c_char,
) -> bool {
    false
}

#[no_mangle]
pub unsafe extern "C" fn juling_prefs_save_mixed_input(
    _dir_utf8: *const c_char,
    _value: bool,
    _err_out: *mut *mut c_char,
) -> bool {
    false
}

#[no_mangle]
pub unsafe extern "C" fn juling_prefs_save_prediction(
    _dir_utf8: *const c_char,
    _value: bool,
    _err_out: *mut *mut c_char,
) -> bool {
    false
}

#[no_mangle]
pub unsafe extern "C" fn juling_prefs_save_horizontal(
    _dir_utf8: *const c_char,
    _value: bool,
    _err_out: *mut *mut c_char,
) -> bool {
    false
}

#[no_mangle]
pub unsafe extern "C" fn juling_prefs_save_memory(
    _dir_utf8: *const c_char,
    _value: bool,
    _err_out: *mut *mut c_char,
) -> bool {
    false
}

#[no_mangle]
pub unsafe extern "C" fn juling_prefs_clear_memory(
    _dir_utf8: *const c_char,
    _err_out: *mut *mut c_char,
) -> bool {
    false
}

#[no_mangle]
pub unsafe extern "C" fn juling_library_open(
    _dir_utf8: *const c_char,
    _err_out: *mut *mut c_char,
) -> *mut JuLingLibrary {
    ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn juling_library_free(lib: *mut JuLingLibrary) {
    if !lib.is_null() {
        drop(Box::from_raw(lib));
    }
}

#[no_mangle]
pub unsafe extern "C" fn juling_library_count(_lib: *const JuLingLibrary) -> usize {
    0
}

#[no_mangle]
pub unsafe extern "C" fn juling_library_entry_at(
    _lib: *const JuLingLibrary,
    _index: usize,
    _out: *mut JuLingPhraseEntry,
) -> bool {
    false
}

#[no_mangle]
pub unsafe extern "C" fn juling_library_categories_json(_lib: *const JuLingLibrary) -> *mut c_char {
    ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn juling_library_suggest_code(_lib: *const JuLingLibrary) -> *mut c_char {
    ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn juling_library_save(
    _lib: *mut JuLingLibrary,
    _index_or_neg1: i64,
    _code_utf8: *const c_char,
    _title_utf8: *const c_char,
    _text_utf8: *const c_char,
    _category_utf8: *const c_char,
    _starred: bool,
    _saved_index_out: *mut usize,
    _err_out: *mut *mut c_char,
) -> bool {
    false
}

#[no_mangle]
pub unsafe extern "C" fn juling_library_delete_many(
    _lib: *mut JuLingLibrary,
    _indices: *const usize,
    _count: usize,
    _err_out: *mut *mut c_char,
) -> bool {
    false
}

#[no_mangle]
pub unsafe extern "C" fn juling_library_organize(
    _lib: *mut JuLingLibrary,
    _indices: *const usize,
    _count: usize,
    _category_nullable: *const c_char,
    _starred_tri: i8,
    _err_out: *mut *mut c_char,
) -> bool {
    false
}

#[no_mangle]
pub unsafe extern "C" fn juling_library_export(
    _lib: *const JuLingLibrary,
    _path_utf8: *const c_char,
    _indices: *const usize,
    _count: usize,
    _exported_count_out: *mut usize,
    _err_out: *mut *mut c_char,
) -> bool {
    false
}

#[no_mangle]
pub unsafe extern "C" fn juling_library_preview_import(
    _lib: *const JuLingLibrary,
    _path_utf8: *const c_char,
    _added_out: *mut usize,
    _skipped_out: *mut usize,
    _err_out: *mut *mut c_char,
) -> *mut JuLingImportPlan {
    ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn juling_library_apply_import(
    _lib: *mut JuLingLibrary,
    plan: *mut JuLingImportPlan,
    _err_out: *mut *mut c_char,
) -> bool {
    juling_import_plan_free(plan);
    false
}

#[no_mangle]
pub unsafe extern "C" fn juling_import_plan_free(plan: *mut JuLingImportPlan) {
    if !plan.is_null() {
        drop(Box::from_raw(plan));
    }
}
