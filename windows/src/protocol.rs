//! The only shared surface between the tray and the GPUI Kit helper is a
//! pair of inherited pipes. See ui/PROTOCOL.md for the v2 wire format.
use crate::{config::Layout, i18n};
use kotoha_core::{Bindings, Lang, LangPref, Shortcut, ThemePref};
use std::io::{self, BufRead};

const MAX_IPC_LINE_BYTES: usize = 4 * 1024;

#[derive(Debug, PartialEq)]
pub enum Request {
    Ready,
    Record(String),
    Cancel,
    Change(String, Option<String>),
    Language(LangPref),
    Theme(ThemePref),
    Refresh,
    Unsupported,
    Invalid,
    Quit,
}

/// Read at most `MAX_IPC_LINE_BYTES` per line from the child stdout pipe.
/// Oversized lines are drained to `\n` and returned as `Ok(Some(None))` without
/// unbounded allocation.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn read_bounded_line(
    input: &mut impl BufRead,
    buf: &mut Vec<u8>,
) -> io::Result<Option<Option<String>>> {
    buf.clear();
    let mut overflowed = false;
    loop {
        let available = input.fill_buf()?;
        if available.is_empty() {
            if buf.is_empty() && !overflowed {
                return Ok(None);
            }
            break;
        }
        if let Some(pos) = available.iter().position(|&b| b == b'\n') {
            if !overflowed {
                let slice = &available[..pos];
                if buf.len() + slice.len() <= MAX_IPC_LINE_BYTES {
                    buf.extend_from_slice(slice);
                } else {
                    overflowed = true;
                    buf.clear();
                }
            }
            input.consume(pos + 1);
            break;
        }
        let len = available.len();
        if !overflowed {
            if buf.len() + len <= MAX_IPC_LINE_BYTES {
                buf.extend_from_slice(available);
            } else {
                overflowed = true;
                buf.clear();
            }
        }
        input.consume(len);
    }
    if overflowed {
        return Ok(Some(None));
    }
    if buf.last() == Some(&b'\r') {
        buf.pop();
    }
    Ok(Some(String::from_utf8(std::mem::take(buf)).ok()))
}

pub fn parse(line: &str) -> Option<Request> {
    Some(match line.split('\t').collect::<Vec<_>>().as_slice() {
        ["ready"] => Request::Ready,
        ["record", id] => Request::Record(id.to_string()),
        ["cancel"] => Request::Cancel,
        ["set", id, value] => Request::Change(id.to_string(), Some(value.to_string())),
        ["clear", id] => Request::Change(id.to_string(), None),
        ["lang", value] => match LangPref::parse(value) {
            Some(pref) => Request::Language(pref),
            None => Request::Invalid,
        },
        ["theme", value] => match ThemePref::parse(value) {
            Some(pref) => Request::Theme(pref),
            None => Request::Invalid,
        },
        ["record" | "set" | "clear" | "cancel" | "lang" | "theme", ..] => Request::Invalid,
        ["refresh"] => Request::Refresh,
        ["select" | "login" | "hint" | "icon" | "badge", ..] => Request::Unsupported,
        ["quit"] => Request::Quit,
        _ => return None,
    })
}

fn field(text: &str) -> String {
    text.replace(['\t', '\r', '\n'], " ")
}

pub fn snapshot(
    layouts: &[Layout],
    configured: Option<&Bindings>,
    registered: impl Fn(&str) -> Option<Shortcut>,
    current: Option<isize>,
    lang_pref: LangPref,
    lang: Lang,
    theme_pref: ThemePref,
    tone: &str,
    message: &str,
) -> String {
    let tr = i18n::tr(lang);
    let mut out = format!(
        "state\twindows\t{}\t{}\t{}\t-\t-\t-\t-\t{tone}\t{}\n",
        lang_pref.as_code(),
        lang.as_code(),
        theme_pref.as_code(),
        field(message)
    );
    for layout in layouts {
        let id = layout.id();
        let live = registered(&id);
        let desired = configured.map_or(live, |keys| keys.get(&id));
        let problem = if desired == live {
            ""
        } else if live.is_none() {
            tr.problem_unregistered
        } else {
            tr.problem_pending
        };
        let canonical = desired.map(|key| key.to_string()).unwrap_or_default();
        let active = u8::from(Some(layout.handle) == current);
        out.push_str(&format!(
            "source\t{id}\t{}\t\t\t{canonical}\t{canonical}\t{active}\t{problem}\n",
            field(&layout.name)
        ));
    }
    out.push_str("end\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tsv_snapshot_retains_all_fields_and_sanitizes_text() {
        let layouts = [
            Layout {
                handle: 0x04090409,
                name: "English\tUS".into(),
            },
            Layout {
                handle: 0x04110411,
                name: "日本語".into(),
            },
        ];
        let keys = Bindings::parse("04090409=Ctrl+Alt+Shift+E\n04110411=").unwrap();
        let out = snapshot(
            &layouts,
            Some(&keys),
            |_| None,
            Some(layouts[1].handle),
            LangPref::Auto,
            Lang::En,
            ThemePref::Dark,
            "error",
            "一\r\n二",
        );
        assert_eq!(
            out,
            concat!(
                "state\twindows\tauto\ten\tdark\t-\t-\t-\t-\terror\t一  二\n",
                "source\t04090409\tEnglish US\t\t\tCtrl+Alt+Shift+E\tCtrl+Alt+Shift+E\t0\tUnregistered\n",
                "source\t04110411\t日本語\t\t\t\t\t1\t\n",
                "end\n"
            )
        );
    }

    #[test]
    fn distinguish_edits_malformed_commands_and_oversized_lines() {
        assert_eq!(
            parse("record\t04110411"),
            Some(Request::Record("04110411".into()))
        );
        assert_eq!(
            parse("set\t04110411\tF6"),
            Some(Request::Change("04110411".into(), Some("F6".into())))
        );
        assert_eq!(
            parse("clear\t04110411"),
            Some(Request::Change("04110411".into(), None))
        );
        assert_eq!(parse("lang\tja"), Some(Request::Language(LangPref::Ja)));
        assert_eq!(parse("lang\tinvalid"), Some(Request::Invalid));
        assert_eq!(parse("theme\tdark"), Some(Request::Theme(ThemePref::Dark)));
        assert_eq!(parse("theme\tinvalid"), Some(Request::Invalid));
        assert_eq!(parse("badge\t1"), Some(Request::Unsupported));
        assert_eq!(parse("set\t04110411"), Some(Request::Invalid));
        assert_eq!(parse("GPUI diagnostic"), None);
        assert_eq!(parse("quit"), Some(Request::Quit));

        let stream = format!("ready\r\n{}\nquit\n", "a".repeat(MAX_IPC_LINE_BYTES + 512));
        let mut reader = stream.as_bytes();
        let mut buf = Vec::new();
        assert_eq!(
            read_bounded_line(&mut reader, &mut buf).unwrap(),
            Some(Some("ready".into()))
        );
        assert_eq!(
            read_bounded_line(&mut reader, &mut buf).unwrap(),
            Some(None)
        );
        assert_eq!(
            read_bounded_line(&mut reader, &mut buf).unwrap(),
            Some(Some("quit".into()))
        );
        assert_eq!(read_bounded_line(&mut reader, &mut buf).unwrap(), None);
    }
}
