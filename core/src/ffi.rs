//! Narrow synchronous interface for Swift. See include/kotoha.h.
use super::{Bindings, Lang, Shortcut};
use std::ffi::{c_char, c_void, CStr, CString};
use std::ptr;

const OK: i32 = 0;
const INVALID: i32 = 1;
const BUFFER_TOO_SMALL: i32 = 2;
type Visit = unsafe extern "C" fn(*mut c_void, *const c_char, u32, u32);

/// Write at most capacity bytes, including a final NUL, without splitting UTF-8.
/// The destination must be null or writable for capacity bytes.
unsafe fn write_text(dest: *mut c_char, capacity: usize, value: &str) {
    if dest.is_null() || capacity == 0 {
        return;
    }
    let mut len = value.len().min(capacity - 1);
    while !value.is_char_boundary(len) {
        len -= 1;
    }
    // SAFETY: the caller provided writable memory disjoint from the Rust string.
    unsafe {
        ptr::copy_nonoverlapping(value.as_ptr().cast::<c_char>(), dest, len);
        dest.add(len).write(0);
    }
}

/// # Safety
/// A non-null output must be writable for capacity bytes.
#[no_mangle]
pub unsafe extern "C" fn kh_format(
    key: u32,
    modifiers: u32,
    output: *mut c_char,
    capacity: usize,
) -> i32 {
    let Ok(shortcut) = Shortcut::new(key, modifiers) else {
        unsafe { write_text(output, capacity, "") };
        return INVALID;
    };
    let text = shortcut.to_string();
    if output.is_null() || capacity <= text.len() {
        unsafe { write_text(output, capacity, "") };
        return BUFFER_TOO_SMALL;
    }
    unsafe { write_text(output, capacity, &text) };
    OK
}

/// # Safety
/// Non-null config and lang must be readable C strings. Non-null error must be
/// writable for capacity bytes. No aliasing. The callback may use the source
/// pointer only until it returns, and must not unwind across the FFI boundary.
#[no_mangle]
pub unsafe extern "C" fn kh_parse_in(
    config: *const c_char,
    lang: *const c_char,
    context: *mut c_void,
    visit: Option<Visit>,
    error: *mut c_char,
    capacity: usize,
) -> i32 {
    let resolved = if lang.is_null() {
        Lang::ZhHans
    } else {
        unsafe { CStr::from_ptr(lang) }
            .to_str()
            .map(Lang::from_tag)
            .unwrap_or(Lang::ZhHans)
    };
    let fail = |reason: &str| {
        unsafe { write_text(error, capacity, reason) };
        INVALID
    };
    if config.is_null() {
        return fail(match resolved {
            Lang::ZhHans => "缺少配置文本",
            Lang::En => "Missing configuration text",
            Lang::Ja => "設定テキストがありません",
        });
    }
    let Ok(text) = unsafe { CStr::from_ptr(config) }.to_str() else {
        return fail(match resolved {
            Lang::ZhHans => "配置文件必须使用 UTF-8 编码",
            Lang::En => "Configuration must be valid UTF-8",
            Lang::Ja => "設定ファイルは UTF-8 で保存してください",
        });
    };
    let bindings = match Bindings::parse_in(text, resolved) {
        Ok(parsed) => parsed,
        Err(reason) => return fail(&reason),
    };
    unsafe { write_text(error, capacity, "") };
    if let Some(visit) = visit {
        for (id, shortcut) in bindings.iter() {
            // IDs are substrings of a CStr so cannot contain interior NUL.
            let Ok(source) = CString::new(id) else {
                return fail(match resolved {
                    Lang::ZhHans => "输入源 ID 含有空字符",
                    Lang::En => "Input source ID contains a NUL byte",
                    Lang::Ja => "入力ソース ID に NUL 文字が含まれています",
                });
            };
            unsafe { visit(context, source.as_ptr(), shortcut.key, shortcut.modifiers) };
        }
    }
    OK
}

/// # Safety
/// Equivalent to `kh_parse_in` with the default (`zh-Hans`) diagnostic locale.
#[no_mangle]
pub unsafe extern "C" fn kh_parse(
    config: *const c_char,
    context: *mut c_void,
    visit: Option<Visit>,
    error: *mut c_char,
    capacity: usize,
) -> i32 {
    unsafe { kh_parse_in(config, ptr::null(), context, visit, error, capacity) }
}
