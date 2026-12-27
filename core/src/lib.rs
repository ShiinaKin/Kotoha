//! Portable Kotoha shortcuts. The numeric representation is Win32 VK + MOD_*.
//! Codes 0x100..=0x17f preserve keys only present on a Mac keyboard.
#![deny(unsafe_op_in_unsafe_fn)]

mod ffi;

use std::collections::HashMap;
use std::fmt;

const ALT: u32 = 1;
const CTRL: u32 = 2;
const SHIFT: u32 = 4;
const WIN: u32 = 8;
const MODIFIERS: &[(u32, &str)] = &[(CTRL, "Ctrl"), (ALT, "Alt"), (SHIFT, "Shift"), (WIN, "Win")];

/// Maximum configuration file/text size accepted by the parser (64 KiB).
pub const MAX_CONFIG_BYTES: usize = 64 * 1024;

/// Active UI language resolved from user preference or OS locale.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum Lang {
    #[default]
    ZhHans,
    En,
    Ja,
}

impl Lang {
    pub const fn as_code(self) -> &'static str {
        match self {
            Self::ZhHans => "zh-Hans",
            Self::En => "en",
            Self::Ja => "ja",
        }
    }

    pub fn from_tag(tag: &str) -> Self {
        let lower = tag.trim().to_ascii_lowercase();
        if lower.starts_with("zh") {
            Self::ZhHans
        } else if lower.starts_with("ja") {
            Self::Ja
        } else {
            Self::En
        }
    }
}

/// Persisted language preference (`auto` follows the host OS UI language).
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum LangPref {
    #[default]
    Auto,
    ZhHans,
    En,
    Ja,
}

impl LangPref {
    pub const ALL: [Self; 4] = [Self::Auto, Self::ZhHans, Self::En, Self::Ja];

    pub const fn as_code(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::ZhHans => "zh-Hans",
            Self::En => "en",
            Self::Ja => "ja",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        let lower = text.trim().to_ascii_lowercase();
        match lower.as_str() {
            "auto" => Some(Self::Auto),
            "zh" | "zh-hans" | "zh_hans" | "zh-cn" | "zh_cn" => Some(Self::ZhHans),
            "en" | "en-us" | "en_us" | "en-gb" | "en_gb" => Some(Self::En),
            "ja" | "ja-jp" | "ja_jp" => Some(Self::Ja),
            _ => None,
        }
    }

    pub const fn resolve(self, system: Lang) -> Lang {
        match self {
            Self::Auto => system,
            Self::ZhHans => Lang::ZhHans,
            Self::En => Lang::En,
            Self::Ja => Lang::Ja,
        }
    }
}

/// Persisted UI theme preference (`auto` follows the host OS appearance).
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum ThemePref {
    #[default]
    Auto,
    Light,
    Dark,
}

impl ThemePref {
    pub const ALL: [Self; 3] = [Self::Auto, Self::Light, Self::Dark];

    pub const fn as_code(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "auto" | "system" => Some(Self::Auto),
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }
}

// Names are independent of the active keyboard layout. Punctuation is spelled
// out to avoid collisions with the config's '+' and '=' delimiters.
const KEYS: &[(u32, &str)] = &[
    (0x08, "Backspace"),
    (0x09, "Tab"),
    (0x0c, "Clear"),
    (0x0d, "Enter"),
    (0x1b, "Esc"),
    (0x20, "Space"),
    (0x21, "PgUp"),
    (0x22, "PgDown"),
    (0x23, "End"),
    (0x24, "Home"),
    (0x25, "Left"),
    (0x26, "Up"),
    (0x27, "Right"),
    (0x28, "Down"),
    (0x2d, "Insert"),
    (0x2e, "Delete"),
    (0x2f, "Help"),
    (0x6a, "NumMultiply"),
    (0x6b, "NumAdd"),
    (0x6c, "NumSeparator"),
    (0x6d, "NumSubtract"),
    (0x6e, "NumDecimal"),
    (0x6f, "NumDivide"),
    (0xba, "Semicolon"),
    (0xbb, "Equal"),
    (0xbc, "Comma"),
    (0xbd, "Minus"),
    (0xbe, "Period"),
    (0xbf, "Slash"),
    (0xc0, "Grave"),
    (0xdb, "LeftBracket"),
    (0xdc, "Backslash"),
    (0xdd, "RightBracket"),
    (0xde, "Quote"),
    (0xe2, "IsoBackslash"),
];

fn key_name(key: u32) -> Option<String> {
    match key {
        0x30..=0x39 | 0x41..=0x5a => Some((key as u8 as char).to_string()),
        0x60..=0x69 => Some(format!("Num{}", key - 0x60)),
        0x70..=0x83 => Some(format!("F{}", key - 0x6f)),
        0x100..=0x17f => Some(format!("Mac{}", key - 0x100)),
        _ => KEYS
            .iter()
            .find(|&&(vk, _)| vk == key)
            .map(|&(_, name)| name.to_owned()),
    }
}

fn key_code(name: &str) -> Option<u32> {
    let name = name.to_ascii_lowercase();
    if let [byte] = name.as_bytes() {
        if byte.is_ascii_alphanumeric() {
            return Some(byte.to_ascii_uppercase().into());
        }
    }
    for (prefix, base, min, max) in [
        ("num", 0x60, 0, 9),
        ("f", 0x6f, 1, 20),
        ("mac", 0x100, 0, 127),
    ] {
        if let Some(digits) = name.strip_prefix(prefix) {
            if let Ok(number) = digits.parse::<u32>() {
                if (min..=max).contains(&number) && number.to_string() == digits {
                    return Some(base + number);
                }
            }
        }
    }
    let name = match name.as_str() {
        "escape" => "Esc",
        "return" => "Enter",
        "pageup" => "PgUp",
        "pagedown" => "PgDown",
        "equals" | "plus" => "Equal",
        other => other,
    };
    KEYS.iter()
        .find(|(_, label)| label.eq_ignore_ascii_case(name))
        .map(|&(vk, _)| vk)
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Shortcut {
    pub key: u32,
    pub modifiers: u32,
}

impl Shortcut {
    /// Validate a keystroke before registering it or persisting it to a file.
    pub fn new(key: u32, modifiers: u32) -> Result<Self, String> {
        Self::new_in(key, modifiers, Lang::ZhHans)
    }

    pub fn new_in(key: u32, modifiers: u32, lang: Lang) -> Result<Self, String> {
        if modifiers & !(ALT | CTRL | SHIFT | WIN) != 0 {
            return Err(match lang {
                Lang::ZhHans => "快捷键含有不支持的修饰键",
                Lang::En => "Shortcut contains unsupported modifiers",
                Lang::Ja => "ショートカットに未対応の修飾キーが含まれています",
            }
            .into());
        }
        if key_name(key).is_none() {
            return Err(match lang {
                Lang::ZhHans => format!("不支持按键代码 {key}"),
                Lang::En => format!("Unsupported key code {key}"),
                Lang::Ja => format!("未対応のキーコード {key}"),
            });
        }
        if modifiers & (ALT | CTRL | WIN) == 0 && !(0x70..=0x83).contains(&key) {
            return Err(match lang {
                Lang::ZhHans => "除 F1–F20 外，快捷键须包含 Ctrl、Alt 或 Win（⌘）",
                Lang::En => "Shortcuts other than F1–F20 must include Ctrl, Alt, or Win (⌘)",
                Lang::Ja => "F1–F20 以外のショートカットには Ctrl、Alt、または Win（⌘）が必要です",
            }
            .into());
        }
        Ok(Self { key, modifiers })
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        Self::parse_in(text, Lang::ZhHans)
    }

    pub fn parse_in(text: &str, lang: Lang) -> Result<Self, String> {
        let mut pieces = text.split('+');
        let last = pieces.next_back().unwrap_or_default().trim();
        if last.is_empty() {
            return Err(match lang {
                Lang::ZhHans => "请在快捷键末尾填写按键名称",
                Lang::En => "Specify a key name at the end of the shortcut",
                Lang::Ja => "ショートカットの末尾にキー名を指定してください",
            }
            .into());
        }
        let mut modifiers = 0;
        for part in pieces {
            let trimmed = part.trim();
            let bit = match trimmed.to_ascii_lowercase().as_str() {
                "control" | "ctrl" => CTRL,
                "option" | "alt" => ALT,
                "shift" => SHIFT,
                "command" | "cmd" | "win" => WIN,
                _ => {
                    return Err(match lang {
                        Lang::ZhHans => format!("无法识别修饰键“{trimmed}”"),
                        Lang::En => format!("Unrecognized modifier \"{trimmed}\""),
                        Lang::Ja => format!("修飾キー「{trimmed}」を認識できません"),
                    });
                }
            };
            if modifiers & bit != 0 {
                return Err(match lang {
                    Lang::ZhHans => format!("修饰键“{trimmed}”重复"),
                    Lang::En => format!("Duplicate modifier \"{trimmed}\""),
                    Lang::Ja => format!("修飾キー「{trimmed}」が重複しています"),
                });
            }
            modifiers |= bit;
        }
        let key = key_code(last).ok_or_else(|| match lang {
            Lang::ZhHans => format!("无法识别按键“{last}”"),
            Lang::En => format!("Unrecognized key \"{last}\""),
            Lang::Ja => format!("キー「{last}」を認識できません"),
        })?;
        Self::new_in(key, modifiers, lang)
    }
}

impl fmt::Display for Shortcut {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        for &(bit, label) in MODIFIERS {
            if self.modifiers & bit != 0 {
                write!(out, "{label}+")?;
            }
        }
        match key_name(self.key) {
            Some(name) => out.write_str(&name),
            None => write!(out, "Unknown({})", self.key),
        }
    }
}

/// Source IDs are opaque, case-sensitive strings. Keep file order and remember
/// disabled lines so new input sources can be added without re-enabling old ones.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Bindings(Vec<(String, Option<Shortcut>)>);

impl Bindings {
    pub fn parse(text: &str) -> Result<Self, String> {
        Self::parse_in(text, Lang::ZhHans)
    }

    pub fn parse_in(text: &str, lang: Lang) -> Result<Self, String> {
        if text.len() > MAX_CONFIG_BYTES {
            return Err(match lang {
                Lang::ZhHans => "配置文件过大（上限 64 KB）",
                Lang::En => "Configuration exceeds the 64 KB size limit",
                Lang::Ja => "設定ファイルが大きすぎます（上限 64 KB）",
            }
            .into());
        }
        let mut result = Self::default();
        let mut ids = HashMap::new();
        let mut shortcuts = HashMap::new();
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        for (index, raw) in text.lines().enumerate() {
            let line = index + 1;
            if raw.contains('\0') {
                return Err(match lang {
                    Lang::ZhHans => format!("第 {line} 行含有空字符，请用 UTF-8 保存文件"),
                    Lang::En => format!("Line {line} contains a NUL byte; save the file as UTF-8"),
                    Lang::Ja => {
                        format!("{line} 行目に NUL 文字が含まれています。UTF-8 で保存してください")
                    }
                });
            }
            let content = raw.trim();
            if content.is_empty() || content.starts_with('#') {
                continue;
            }
            let (id, value) = content.split_once('=').ok_or_else(|| match lang {
                Lang::ZhHans => format!("第 {line} 行缺少等号，格式应为“输入源 ID = 快捷键”"),
                Lang::En => {
                    format!("Line {line} is missing '=' (expected \"source_id = shortcut\")")
                }
                Lang::Ja => {
                    format!("{line} 行目に '=' がありません（「入力ソース ID = ショートカット」の形式で記述してください）")
                }
            })?;
            let id = id.trim();
            if id.is_empty() || id.chars().any(char::is_control) {
                return Err(match lang {
                    Lang::ZhHans => format!("第 {line} 行输入源 ID 为空或含有控制字符"),
                    Lang::En => format!("Line {line} has an empty or invalid input source ID"),
                    Lang::Ja => format!("{line} 行目の入力ソース ID が空か制御文字を含んでいます"),
                });
            }
            if let Some(first) = ids.insert(id, line) {
                return Err(match lang {
                    Lang::ZhHans => format!("第 {line} 行与第 {first} 行重复指定了输入源“{id}”"),
                    Lang::En => {
                        format!("Line {line} duplicates input source \"{id}\" from line {first}")
                    }
                    Lang::Ja => {
                        format!("{line} 行目と {first} 行目で入力ソース「{id}」が重複しています")
                    }
                });
            }
            let value = value.trim();
            let shortcut = if value.is_empty() {
                None
            } else {
                let shortcut = Shortcut::parse_in(value, lang).map_err(|why| match lang {
                    Lang::ZhHans => format!("第 {line} 行，{why}"),
                    Lang::En => format!("Line {line}: {why}"),
                    Lang::Ja => format!("{line} 行目: {why}"),
                })?;
                if let Some(first) = shortcuts.insert(shortcut, line) {
                    return Err(match lang {
                        Lang::ZhHans => {
                            format!("第 {line} 行与第 {first} 行使用了相同的快捷键 {shortcut}")
                        }
                        Lang::En => {
                            format!("Line {line} and line {first} use the same shortcut {shortcut}")
                        }
                        Lang::Ja => {
                            format!("{line} 行目と {first} 行目で同じショートカット {shortcut} が使われています")
                        }
                    });
                }
                Some(shortcut)
            };
            result.0.push((id.to_owned(), shortcut));
        }
        Ok(result)
    }

    /// Only enabled shortcuts, in their original order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, Shortcut)> {
        self.0
            .iter()
            .filter_map(|(id, shortcut)| shortcut.map(|s| (id.as_str(), s)))
    }

    pub fn get(&self, id: &str) -> Option<Shortcut> {
        self.iter()
            .find(|&(name, _)| name == id)
            .map(|(_, shortcut)| shortcut)
    }

    /// Includes explicitly disabled sources.
    pub fn has_id(&self, id: &str) -> bool {
        self.0.iter().any(|(name, _)| name == id)
    }
}

#[cfg(test)]
mod tests;
