use std::borrow::Cow;

pub fn output(text: &str, simplified: bool) -> Cow<'_, str> {
    if simplified {
        map_chinese(text, 0x0200_0000)
    } else {
        Cow::Borrowed(text)
    }
}

pub fn traditional(text: &str) -> Cow<'_, str> {
    map_chinese(text, 0x0400_0000)
}

#[cfg(windows)]
fn map_chinese(text: &str, flags: u32) -> Cow<'_, str> {
    use std::{ffi::c_void, ptr};

    #[link(name = "kernel32")]
    extern "system" {
        fn LCMapStringEx(
            locale: *const u16,
            flags: u32,
            source: *const u16,
            source_len: i32,
            dest: *mut u16,
            dest_len: i32,
            version: *mut c_void,
            reserved: *mut c_void,
            sort_handle: isize,
        ) -> i32;
    }

    if text.is_ascii() {
        return Cow::Borrowed(text);
    }
    let source: Vec<_> = text.encode_utf16().collect();
    let Ok(len) = i32::try_from(source.len()) else {
        return Cow::Borrowed(text);
    };
    let locale = [
        b'z' as u16,
        b'h' as u16,
        b'-' as u16,
        b'T' as u16,
        b'W' as u16,
        0,
    ];
    let map = |dest, capacity| unsafe {
        LCMapStringEx(
            locale.as_ptr(),
            flags,
            source.as_ptr(),
            len,
            dest,
            capacity,
            ptr::null_mut(),
            ptr::null_mut(),
            0,
        )
    };
    let required = map(ptr::null_mut(), 0);
    if required <= 0 {
        return Cow::Borrowed(text);
    }
    let mut output = vec![0; required as usize];
    let written = map(output.as_mut_ptr(), required);
    if written <= 0 {
        return Cow::Borrowed(text);
    }
    String::from_utf16(&output[..written as usize]).map_or(Cow::Borrowed(text), Cow::Owned)
}

#[cfg(not(windows))]
fn map_chinese(text: &str, _: u32) -> Cow<'_, str> {
    Cow::Borrowed(text)
}
