//! Only the parent process knows the OS's native IDs and persistent settings.
use async_channel::Sender;
use kotoha_core::{Lang, LangPref, ThemePref};
use std::io::{self, BufRead, Write};

const MAX_IPC_LINE_BYTES: usize = 16 * 1024;
const MAX_SNAPSHOT_SOURCES: usize = 512;

#[derive(Default, Debug)]
pub struct Source {
    pub id: String,
    pub name: String,
    pub language: String,
    pub badge: String,
    pub canonical: String,
    pub label: String,
    pub active: bool,
    pub problem: String,
}

#[derive(Default, Debug)]
pub struct State {
    pub mac: bool,
    pub lang_pref: LangPref,
    pub lang: Lang,
    pub theme_pref: ThemePref,
    pub icon: bool,
    pub badge: bool,
    pub hint: bool,
    pub login: u8,
    pub tone: String,
    pub message: String,
    pub sources: Vec<Source>,
}

#[derive(Debug)]
pub enum Incoming {
    Snapshot(State),
    Active(String),
    Focus,
}

impl State {
    pub fn set_active(&mut self, id: &str) {
        for source in &mut self.sources {
            source.active = source.id == id;
        }
    }
}

fn read_bounded_line(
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

fn windows_language(id: &str, lang: Lang) -> (&'static str, &'static str) {
    let primary = u32::from_str_radix(id, 16).unwrap_or(0) & 0x3ff;
    match primary {
        0x09 => (
            "A",
            match lang {
                Lang::ZhHans => "英语",
                Lang::En => "English",
                Lang::Ja => "英語",
            },
        ),
        0x04 => (
            "中",
            match lang {
                Lang::ZhHans => "中文",
                Lang::En => "Chinese",
                Lang::Ja => "中国語",
            },
        ),
        0x11 => (
            "あ",
            match lang {
                Lang::ZhHans => "日语",
                Lang::En => "Japanese",
                Lang::Ja => "日本語",
            },
        ),
        0x12 => (
            "한",
            match lang {
                Lang::ZhHans => "韩语",
                Lang::En => "Korean",
                Lang::Ja => "韓国語",
            },
        ),
        _ => (
            "⌨",
            match lang {
                Lang::ZhHans => "键盘布局",
                Lang::En => "Keyboard layout",
                Lang::Ja => "キーボード配列",
            },
        ),
    }
}

pub fn read(mut input: impl BufRead, tx: Sender<Incoming>) {
    let mut pending: Option<State> = None;
    let mut buf = Vec::new();
    while let Ok(Some(maybe_line)) = read_bounded_line(&mut input, &mut buf) {
        let Some(line) = maybe_line else {
            pending = None;
            continue;
        };
        let parts: Vec<_> = line.split('\t').collect();
        match parts.as_slice() {
            ["active", id]
                if pending.is_none()
                    && id.len() == 8
                    && id.bytes().all(|b| b.is_ascii_hexdigit()) =>
            {
                if tx
                    .send_blocking(Incoming::Active(id.to_ascii_uppercase()))
                    .is_err()
                {
                    break;
                }
            }
            ["focus"] => {
                if tx.send_blocking(Incoming::Focus).is_err() {
                    break;
                }
            }
            [
                "state",
                platform,
                lang_pref,
                lang,
                theme_pref,
                icon,
                badge,
                hint,
                login,
                tone,
                message,
            ] => {
                let resolved = Lang::from_tag(lang);
                pending = Some(State {
                    mac: *platform == "macos",
                    lang_pref: LangPref::parse(lang_pref).unwrap_or(LangPref::Auto),
                    lang: resolved,
                    theme_pref: ThemePref::parse(theme_pref).unwrap_or(ThemePref::Auto),
                    icon: *icon == "1",
                    badge: *badge == "1",
                    hint: *hint == "1",
                    login: login.parse().unwrap_or_default(),
                    tone: tone.to_string(),
                    message: message.to_string(),
                    sources: Vec::new(),
                });
            }
            [
                "state",
                platform,
                lang_pref,
                lang,
                icon,
                badge,
                hint,
                login,
                tone,
                message,
            ] => {
                let resolved = Lang::from_tag(lang);
                pending = Some(State {
                    mac: *platform == "macos",
                    lang_pref: LangPref::parse(lang_pref).unwrap_or(LangPref::Auto),
                    lang: resolved,
                    theme_pref: ThemePref::Auto,
                    icon: *icon == "1",
                    badge: *badge == "1",
                    hint: *hint == "1",
                    login: login.parse().unwrap_or_default(),
                    tone: tone.to_string(),
                    message: message.to_string(),
                    sources: Vec::new(),
                });
            }
            ["state", platform, icon, hint, login, tone, message] => {
                pending = Some(State {
                    mac: *platform == "macos",
                    lang_pref: LangPref::Auto,
                    lang: Lang::ZhHans,
                    theme_pref: ThemePref::Auto,
                    icon: *icon == "1",
                    badge: false,
                    hint: *hint == "1",
                    login: login.parse().unwrap_or_default(),
                    tone: tone.to_string(),
                    message: message.to_string(),
                    sources: Vec::new(),
                });
            }
            [
                "source",
                id,
                name,
                language,
                badge,
                key,
                label,
                active,
                problem,
            ] => {
                if let Some(state) = &mut pending {
                    if state.sources.len() >= MAX_SNAPSHOT_SOURCES {
                        continue;
                    }
                    let (short, long) = windows_language(id, state.lang);
                    state.sources.push(Source {
                        id: id.to_string(),
                        name: name.to_string(),
                        language: if language.is_empty() && !state.mac {
                            long.into()
                        } else {
                            language.to_string()
                        },
                        badge: if badge.is_empty() {
                            short.into()
                        } else {
                            badge.to_string()
                        },
                        canonical: key.to_string(),
                        label: label.to_string(),
                        active: *active == "1",
                        problem: problem.to_string(),
                    });
                }
            }
            ["end"] => {
                if let Some(s) = pending.take() {
                    if tx.send_blocking(Incoming::Snapshot(s)).is_err() {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
}

pub fn send(fields: &[&str]) {
    if fields.iter().any(|s| s.contains(['\t', '\r', '\n'])) {
        return;
    }
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "{}", fields.join("\t"));
    let _ = out.flush();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn active_layout_change_preserves_feedback_and_bindings() {
        let (tx, rx) = async_channel::unbounded();
        read(
            concat!(
                "state\twindows\ten\ten\t-\t-\t-\t-\tok\tSaved\n",
                "source\t04090409\tEnglish\t\t\tF7\tF7\t1\t\n",
                "source\tE0010804\tPinyin\t\t\tF8\tF8\t0\t\n",
                "end\nactive\tbogus\nactive\tE0010804\n",
            )
            .as_bytes(),
            tx,
        );
        let Incoming::Snapshot(mut state) = rx.try_recv().unwrap() else {
            panic!()
        };
        let Incoming::Active(id) = rx.try_recv().unwrap() else {
            panic!()
        };
        state.set_active(&id);
        assert!(!state.sources[0].active && state.sources[1].active);
        assert_eq!(state.message, "Saved");
        assert_eq!(state.sources[0].canonical, "F7");
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn complete_frames_only_localized_fallbacks_and_oversized_line_drop() {
        let (tx, rx) = async_channel::unbounded();
        let huge = format!("focus\t{}\n", "x".repeat(MAX_IPC_LINE_BYTES + 1024));
        let snapshot = format!(
            "{}{}",
            huge,
            concat!(
                "state\twindows\ten\ten\tdark\t-\t-\t-\t-\tok\t\r\n",
                "source\tE0010804\tPinyin\t\t\t\t\t1\t\r\n",
                "end\r\n",
                "focus\n",
                "state\tmacos\tauto\tja\tlight\t1\t1\t0\t1\tinfo\t\n",
                "source\tcom.apple.ABC\tABC\t英語\tA\tShift+Win+E\t⇧⌘E\t1\t\n",
                "end\n",
                "state\tmacos\tauto\tzh-Hans\tauto\t1\t0\t0\t1\tinfo\t\n"
            )
        );
        read(snapshot.as_bytes(), tx);
        let Incoming::Snapshot(win) = rx.try_recv().unwrap() else {
            panic!()
        };
        assert_eq!(win.lang_pref, LangPref::En);
        assert_eq!(win.lang, Lang::En);
        assert_eq!(win.theme_pref, ThemePref::Dark);
        assert_eq!(win.sources[0].badge, "中");
        assert_eq!(win.sources[0].language, "Chinese");
        assert!(win.sources[0].active && win.sources[0].canonical.is_empty());
        assert!(matches!(rx.try_recv(), Ok(Incoming::Focus)));
        let Incoming::Snapshot(mac) = rx.try_recv().unwrap() else {
            panic!()
        };
        assert!(mac.mac && mac.icon && mac.badge);
        assert_eq!(mac.lang_pref, LangPref::Auto);
        assert_eq!(mac.lang, Lang::Ja);
        assert_eq!(mac.theme_pref, ThemePref::Light);
        assert!(rx.try_recv().is_err());
    }
}
