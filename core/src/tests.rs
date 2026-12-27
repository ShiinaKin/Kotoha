use super::ffi::{kh_format, kh_parse, kh_parse_in};
use super::*;
use std::ffi::{c_char, c_void, CStr, CString};
use std::ptr;

#[test]
fn normalizes_aliases_and_preserves_virtual_keys() {
    for (input, key, flags, output) in [
        ("ctrl+Shift+E", 0x45, 6, "Ctrl+Shift+E"),
        (" Shift + CMD + c ", 0x43, 12, "Shift+Win+C"),
        ("command+shift+j", 0x4a, 12, "Shift+Win+J"),
        ("option+Control+7", 0x37, 3, "Ctrl+Alt+7"),
        ("F1", 0x70, 0, "F1"),
        ("Shift+F20", 0x83, 4, "Shift+F20"),
        ("alt+Num3", 0x63, 1, "Alt+Num3"),
        ("Ctrl+Alt+Equal", 0xbb, 3, "Ctrl+Alt+Equal"),
        ("Alt+Mac127", 0x17f, 1, "Alt+Mac127"),
        ("WIN+Mac0", 0x100, 8, "Win+Mac0"),
    ] {
        let shortcut = Shortcut::parse(input).unwrap();
        assert_eq!(
            shortcut,
            Shortcut {
                key,
                modifiers: flags
            }
        );
        assert_eq!(shortcut.to_string(), output);
    }
}

#[test]
fn every_supported_shortcut_round_trips() {
    for key in 0..=0x180 {
        for modifiers in 0..=16 {
            if let Ok(shortcut) = Shortcut::new(key, modifiers) {
                let text = shortcut.to_string();
                assert!(text.is_ascii() && text.len() < 64);
                assert!(!text.contains(['=', '#', '\0', '\n']));
                assert_eq!(Shortcut::parse(&text), Ok(shortcut));
            }
        }
    }
}

#[test]
fn rejects_unsafe_or_ambiguous_shortcuts() {
    for text in [
        "",
        "+",
        "Ctrl++",
        "Shift+X",
        "Space",
        "Ctrl",
        "F0",
        "F21",
        "Shift+Mac0",
        "Alt+Alt+A",
        "Ctrl+Control+X",
        "Win+Cmd+J",
        "Ctrl+X+Y",
        "Ctrl+é",
        "Ctrl+Mac128",
        "Ctrl+Mac-1",
        "Alt+Num10",
        "F9999999999999999999999",
        "Ctrl+F01",
        "Control++K",
        "Ctrl + K +",
        "Shift+Esc",
        "Ctrl+X\0",
    ] {
        assert!(Shortcut::parse(text).is_err(), "{text:?}");
    }
    for key in [0, 1, 0x10, 0x11, 0x12, 0x84, 0xff, 0x180, u32::MAX] {
        assert!(Shortcut::new(key, ALT).is_err());
    }
    for modifiers in [0, SHIFT, 0x10, 0x4002, u32::MAX] {
        assert!(Shortcut::new(0x41, modifiers).is_err());
    }
    assert!(Shortcut::new(0x70, 0x10).is_err());
}

#[test]
fn accepts_bom_crlf_comments_and_explicit_disabling() {
    let bindings =
        Bindings::parse("\u{feff}  # Test\r\n\r\n X = F1 \r\n输入源 =\nABC = Alt+A").unwrap();
    let entries = bindings.iter().collect::<Vec<_>>();
    assert_eq!(
        entries,
        [
            ("X", Shortcut::parse("F1").unwrap()),
            ("ABC", Shortcut::parse("Alt+A").unwrap())
        ]
    );
    assert!(bindings.has_id("输入源"));
    assert_eq!(bindings.get("输入源"), None);
    assert!(!bindings.has_id("abc"));
    assert_eq!(bindings.get("X"), Some(entries[0].1));
    assert_eq!(Bindings::parse("# empty\n").unwrap().iter().count(), 0);
}

#[test]
fn diagnoses_bad_lines_and_conflicts_even_after_normalization() {
    for text in [
        "one = Ctrl+Shift+J\n# note\ntwo = shift+control+j",
        "one = Ctrl+J\n# note\n one = ",
        "one = \n\n one = F1",
    ] {
        let message = Bindings::parse(text).unwrap_err();
        assert!(message.contains("第 1 行") && message.contains("第 3 行"));
    }
    for text in [
        "= F1",
        "q",
        "q = C",
        "q = F2 = F1",
        "q\0 = F1",
        "q\tq = Alt+W",
    ] {
        assert!(Bindings::parse(text).unwrap_err().contains("第 1 行"));
    }
}

#[test]
fn format_obeys_buffer_capacity_and_never_returns_a_partial_hotkey() {
    let mut buffer = [42 as c_char; 8];
    unsafe {
        assert_eq!(kh_format(0x45, 2, buffer.as_mut_ptr(), 7), 0);
        assert_eq!(CStr::from_ptr(buffer.as_ptr()).to_bytes(), b"Ctrl+E");
        assert_eq!(buffer[7], 42);
        assert_ne!(kh_format(0x45, 2, buffer.as_mut_ptr(), 6), 0);
        assert_eq!(buffer[0], 0);
        buffer[0] = 42;
        assert_ne!(kh_format(0x45, 0, buffer.as_mut_ptr(), 7), 0);
        assert_eq!(buffer[0], 0);
        assert_ne!(kh_format(0x45, 2, ptr::null_mut(), 0), 0);
    }
}

type Visits = Vec<(String, u32, u32)>;

unsafe extern "C" fn collect(context: *mut c_void, id: *const c_char, key: u32, flags: u32) {
    let visits = unsafe { &mut *context.cast::<Visits>() };
    let id = unsafe { CStr::from_ptr(id) }.to_string_lossy().into_owned();
    visits.push((id, key, flags));
}

#[test]
fn parser_visits_all_or_nothing_and_ignores_disabled_ids() {
    let invalid = CString::new("ABC=Shift+Win+E\n重复=Cmd+Shift+E").unwrap();
    let valid = CString::new("ABC=Shift+Win+E\nDisabled=\n简体中文=F10").unwrap();
    let mut visits = Visits::new();
    let context = ptr::addr_of_mut!(visits).cast();
    let mut error = [42 as c_char; 128];
    unsafe {
        assert_ne!(
            kh_parse(
                invalid.as_ptr(),
                context,
                Some(collect),
                error.as_mut_ptr(),
                error.len()
            ),
            0
        );
        assert!(visits.is_empty());
        assert!(CStr::from_ptr(error.as_ptr())
            .to_str()
            .unwrap()
            .contains("第 2 行"));
        assert_eq!(
            kh_parse(
                valid.as_ptr(),
                context,
                Some(collect),
                error.as_mut_ptr(),
                error.len()
            ),
            0
        );
        assert_eq!(error[0], 0);
        assert_eq!(
            visits,
            [
                ("ABC".to_owned(), 0x45, 12),
                ("简体中文".to_owned(), 0x79, 0)
            ]
        );
        assert_eq!(
            kh_parse(valid.as_ptr(), ptr::null_mut(), None, ptr::null_mut(), 0),
            0
        );
    }
}

#[test]
fn ffi_rejects_null_and_invalid_utf8_without_splitting_diagnostics() {
    let bad_utf8 = [0xffu8, 0];
    for config in [ptr::null(), bad_utf8.as_ptr().cast()] {
        for capacity in 0..=32 {
            let mut error = [42 as c_char; 33];
            unsafe {
                assert_ne!(
                    kh_parse(config, ptr::null_mut(), None, error.as_mut_ptr(), capacity),
                    0
                );
            }
            assert_eq!(error[capacity], 42);
            if capacity > 0 {
                let nul = error[..capacity].iter().position(|&x| x == 0).unwrap();
                let bytes = error[..nul].iter().map(|&x| x as u8).collect::<Vec<_>>();
                assert!(std::str::from_utf8(&bytes).is_ok());
            }
        }
    }
}

#[test]
fn resolves_language_preferences_and_localizes_diagnostics() {
    assert_eq!(Lang::from_tag("zh-Hans-CN"), Lang::ZhHans);
    assert_eq!(Lang::from_tag("ja-JP"), Lang::Ja);
    assert_eq!(Lang::from_tag("en-US"), Lang::En);
    assert_eq!(Lang::from_tag("fr-FR"), Lang::En);
    assert_eq!(LangPref::parse("auto").unwrap().resolve(Lang::Ja), Lang::Ja);
    assert_eq!(
        LangPref::parse("en").unwrap().resolve(Lang::ZhHans),
        Lang::En
    );
    assert_eq!(LangPref::parse("ja").unwrap().resolve(Lang::En), Lang::Ja);
    assert_eq!(LangPref::parse("unknown"), None);

    assert_eq!(ThemePref::default(), ThemePref::Auto);
    assert_eq!(ThemePref::parse("auto"), Some(ThemePref::Auto));
    assert_eq!(ThemePref::parse("system"), Some(ThemePref::Auto));
    assert_eq!(ThemePref::parse("LIGHT"), Some(ThemePref::Light));
    assert_eq!(ThemePref::parse(" dark "), Some(ThemePref::Dark));
    assert_eq!(ThemePref::parse("unknown"), None);
    for pref in ThemePref::ALL {
        assert_eq!(ThemePref::parse(pref.as_code()), Some(pref));
    }

    let conflict = "one = Ctrl+E\ntwo = control+e";
    assert!(Bindings::parse_in(conflict, Lang::En)
        .unwrap_err()
        .contains("Line 2 and line 1"));
    assert!(Bindings::parse_in(conflict, Lang::Ja)
        .unwrap_err()
        .contains("2 行目と 1 行目"));

    let bad = CString::new("a = Shift+X").unwrap();
    let en = CString::new("en").unwrap();
    let ja = CString::new("ja").unwrap();
    let mut error = [0 as c_char; 128];
    unsafe {
        assert_ne!(
            kh_parse_in(
                bad.as_ptr(),
                en.as_ptr(),
                ptr::null_mut(),
                None,
                error.as_mut_ptr(),
                error.len()
            ),
            0
        );
        assert!(CStr::from_ptr(error.as_ptr())
            .to_str()
            .unwrap()
            .contains("Line 1:"));
        assert_ne!(
            kh_parse_in(
                bad.as_ptr(),
                ja.as_ptr(),
                ptr::null_mut(),
                None,
                error.as_mut_ptr(),
                error.len()
            ),
            0
        );
        assert!(CStr::from_ptr(error.as_ptr())
            .to_str()
            .unwrap()
            .contains("1 行目:"));
    }
    let oversized = "# ".to_owned() + &"a".repeat(MAX_CONFIG_BYTES);
    assert!(Bindings::parse_in(&oversized, Lang::En)
        .unwrap_err()
        .contains("64 KB"));
}
