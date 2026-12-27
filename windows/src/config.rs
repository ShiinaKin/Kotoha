//! Preserve comments and disabled mappings when updating a shortcut. Add new
//! layouts as disabled entries when opening the advanced text editor.
use crate::i18n;
use kotoha_core::{Bindings, Lang, Shortcut};
use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

pub const MAX_CONFIG_BYTES: usize = kotoha_core::MAX_CONFIG_BYTES;
static NEXT_TMP_NONCE: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug)]
pub struct Layout {
    pub handle: isize, // Full pointer width for WM_INPUTLANGCHANGEREQUEST.
    pub name: String,
}

impl Layout {
    pub fn id(&self) -> String {
        // HKL values can be sign-extended on x64. Use the two documented
        // 16-bit components in the file, never a list index or a translated name.
        format!("{:08X}", self.handle as u32)
    }

    fn default_key(&self) -> &'static str {
        match self.handle & 0x3ff {
            0x09 => "Ctrl+Alt+Shift+E",
            0x04 => "Ctrl+Alt+Shift+C",
            0x11 => "Ctrl+Alt+Shift+J",
            _ => "",
        }
    }
}

/// Read a regular UTF-8 configuration file with an explicit byte cap so a
/// corrupted, redirected or oversized file never stalls the UI thread or OOMs.
pub fn read_bounded(path: &Path, max_bytes: usize) -> io::Result<String> {
    let file = fs::File::open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "configuration path is not a regular file",
        ));
    }
    if meta.len() > max_bytes as u64 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "configuration file exceeds size limit",
        ));
    }
    let mut bytes = Vec::with_capacity((meta.len() as usize).min(max_bytes) + 1);
    file.take((max_bytes as u64) + 1).read_to_end(&mut bytes)?;
    if bytes.len() > max_bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "configuration file exceeds size limit",
        ));
    }
    String::from_utf8(bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

fn open_unique_staging(path: &Path) -> io::Result<(PathBuf, fs::File)> {
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let base_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("kotoha");
    for _ in 0..8 {
        let nonce = NEXT_TMP_NONCE.fetch_add(1, Ordering::Relaxed);
        let staging = path.with_file_name(format!(".{base_name}.{pid}.{nanos:08x}.{nonce}.tmp"));
        match OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&staging)
        {
            Ok(file) => return Ok((staging, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not allocate unique staging file",
    ))
}

/// Write beside the target file with a unique nonce, sync to disk, optionally
/// verify the target was not concurrently modified, and replace in one rename.
pub fn write_atomic(
    path: &Path,
    expected_original: Option<(&str, &str)>,
    updated: &str,
) -> io::Result<()> {
    let (staging, mut file) = open_unique_staging(path)?;
    let result = (|| {
        file.write_all(updated.as_bytes())?;
        file.sync_all()?;
        drop(file);
        if let Some((original, concurrent_msg)) = expected_original {
            if read_bounded(path, MAX_CONFIG_BYTES)? != original {
                return Err(io::Error::other(concurrent_msg));
            }
        }
        fs::rename(&staging, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&staging);
    }
    result
}

pub fn registration_targets<'a>(
    bindings: &'a Bindings,
    edited: Option<&'a str>,
) -> impl Iterator<Item = (&'a str, Shortcut)> {
    bindings
        .iter()
        .filter(move |(id, _)| edited.is_none_or(|target| *id == target))
}

pub fn parse_in(text: &str, lang: Lang) -> Result<Bindings, String> {
    let keys = Bindings::parse_in(&text.to_ascii_uppercase(), lang)?;
    for (id, key) in keys.iter() {
        if id.len() != 8 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(i18n::not_hex_id(lang, id));
        }
        match key.key {
            0x7b => return Err(i18n::f12_reserved_for(lang, id)),
            0x100.. => return Err(i18n::mac_only_key(lang, id, key)),
            _ => (),
        }
    }
    Ok(keys)
}

#[cfg(test)]
pub fn parse(text: &str) -> Result<Bindings, String> {
    parse_in(text, Lang::ZhHans)
}

/// Replace one value without normalizing other whitespace, line endings or BOM.
pub fn patch_in(
    text: &str,
    layout: &Layout,
    key: Option<Shortcut>,
    lang: Lang,
) -> Result<String, String> {
    let keys = parse_in(text, lang)?;
    let id = layout.id();
    let value = key.map(|k| k.to_string()).unwrap_or_default();
    if let Some((other, _)) = keys.iter().find(|&(name, k)| name != id && Some(k) == key) {
        return Err(i18n::key_already_used(lang, &value, other));
    }
    let mut out = String::new();
    let mut found = false;
    for line in text.split_inclusive('\n') {
        if let Some((left, right)) = line.split_once('=') {
            if left
                .trim_start_matches('\u{feff}')
                .trim()
                .eq_ignore_ascii_case(&id)
            {
                let raw = right.trim_end_matches(['\r', '\n']);
                let leading = raw.len() - raw.trim_start().len();
                let end = leading.max(raw.trim_end().len());
                out.push_str(left);
                out.push('=');
                out.push_str(&raw[..leading]);
                out.push_str(&value);
                out.push_str(&right[end..]);
                found = true;
                continue;
            }
        }
        out.push_str(line);
    }
    if !found {
        let newline = if text.contains('\n') && !text.contains("\r\n") {
            "\n"
        } else {
            "\r\n"
        };
        let name = layout.name.replace(['\r', '\n', '\0'], " ");
        out.push_str(&format!(
            "{newline}# {name}{newline}{id} = {value}{newline}"
        ));
    }
    parse_in(&out, lang)?;
    Ok(out)
}

#[cfg(test)]
pub fn patch(text: &str, layout: &Layout, key: Option<Shortcut>) -> Result<String, String> {
    patch_in(text, layout, key, Lang::ZhHans)
}

/// Write beside the original, then replace it in one rename. A failed write
/// must not truncate the user's configuration.
pub fn save_in(path: &Path, original: &str, updated: &str, lang: Lang) -> io::Result<()> {
    write_atomic(
        path,
        Some((original, i18n::tr(lang).config_concurrent_edit)),
        updated,
    )
}

#[cfg(test)]
pub fn save(path: &Path, original: &str, updated: &str) -> io::Result<()> {
    save_in(path, original, updated, Lang::ZhHans)
}

fn entries(layouts: &[Layout], existing: Option<&Bindings>) -> String {
    let mut text = String::new();
    let mut used = Vec::new();
    for layout in layouts {
        let id = layout.id();
        if existing.is_some_and(|b| b.has_id(&id)) {
            continue;
        }
        let mut key = layout.default_key();
        if existing.is_some() || used.contains(&key) {
            key = "";
        }
        used.push(key);
        let name = layout.name.replace(['\r', '\n', '\0'], " ");
        text.push_str(&format!("\r\n# {name}\r\n{id} = {key}\r\n"));
    }
    text
}

pub fn create_in(path: &Path, layouts: &[Layout], lang: Lang) -> io::Result<bool> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = match OpenOptions::new().create_new(true).write(true).open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(false),
        Err(e) => return Err(e),
    };
    let header = i18n::tr(lang).config_header;
    file.write_all(format!("{header}{}", entries(layouts, None)).as_bytes())?;
    Ok(true)
}

#[cfg(test)]
pub fn create(path: &Path, layouts: &[Layout]) -> io::Result<bool> {
    create_in(path, layouts, Lang::ZhHans)
}

pub fn add_missing(path: &Path, layouts: &[Layout]) -> io::Result<()> {
    // Malformed files must remain editable, so leave them untouched.
    if let Ok(text) = read_bounded(path, MAX_CONFIG_BYTES) {
        if let Ok(keys) = parse_in(&text, Lang::ZhHans) {
            let extra = entries(layouts, Some(&keys));
            if !extra.is_empty() {
                OpenOptions::new()
                    .append(true)
                    .open(path)?
                    .write_all(extra.as_bytes())?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layouts() -> Vec<Layout> {
        [0x04090409, 0x08090809, 0xe0010804, 0x04110411, 0x04070407]
            .map(|hkl: u32| Layout {
                handle: hkl as i32 as isize,
                name: "键盘".to_owned(),
            })
            .to_vec()
    }

    #[test]
    fn defaults_cover_english_chinese_japanese_only_once() {
        let text = entries(&layouts(), None);
        let keys = parse(&text).unwrap();
        assert_eq!(keys.iter().count(), 3);
        assert_eq!(
            keys.get("E0010804").unwrap().to_string(),
            "Ctrl+Alt+Shift+C"
        );
        assert_eq!(keys.get("04110411").unwrap().key, 'J' as u32);
        assert_eq!(keys.get("04090409").unwrap().key, 'E' as u32);
        assert!(keys.has_id("08090809") && keys.get("08090809").is_none());
    }

    #[test]
    fn add_disabled_entries_preserving_customizations() {
        let dir = std::env::temp_dir().join(format!("kotoha-config-test-{}", std::process::id()));
        let path = dir.join("shortcuts.txt");
        assert!(create(&path, &layouts()[..1]).unwrap());
        let custom = "\u{feff}# 保留注释\r\n04090409 = F8\r\ne0010804 =\r\n";
        fs::write(&path, custom).unwrap();
        assert!(!create(&path, &layouts()).unwrap());
        add_missing(&path, &layouts()).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with(custom));
        let keys = parse(&text).unwrap();
        assert_eq!(keys.iter().count(), 1);
        assert!(keys.has_id("04110411"));
        add_missing(&path, &layouts()).unwrap();
        assert_eq!(text, fs::read_to_string(&path).unwrap());
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn recorder_changes_only_the_requested_value() {
        let layouts = layouts();
        let key = Shortcut::parse("Ctrl+Alt+J").unwrap();
        let text = "\u{feff}  e0010804  =  F2  \r\n# 说明 = 保留\n04090409 =\n04110411=F3";
        let changed = patch(text, &layouts[2], Some(key)).unwrap();
        assert_eq!(changed, text.replace("F2", "Ctrl+Alt+J"));
        let cleared = patch(&changed, &layouts[2], None).unwrap();
        assert_eq!(cleared, text.replace("F2", ""));
        let enabled = patch(&cleared, &layouts[0], Some(key)).unwrap();
        assert_eq!(
            enabled,
            cleared.replace("04090409 =", "04090409 =Ctrl+Alt+J")
        );
        let added = patch(text, &layouts[4], Some(key)).unwrap();
        assert!(added.starts_with(text));
        assert_eq!(parse(&added).unwrap().get("04070407"), Some(key));
        assert!(patch(&added, &layouts[0], Some(key)).is_err());
        assert!(patch("malformed", &layouts[0], None).is_err());
    }

    #[test]
    fn recorder_does_not_overwrite_concurrent_edits_and_enforces_size_limit() {
        let dir = std::env::temp_dir().join(format!("kotoha-save-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("shortcuts.txt");
        fs::write(&path, "04090409 = F8").unwrap();
        assert!(save(&path, "old text", "new text").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "04090409 = F8");
        save(&path, "04090409 = F8", "04090409 = F9").unwrap();
        assert_eq!(read_bounded(&path, 128).unwrap(), "04090409 = F9");
        assert!(read_bounded(&path, 4).is_err());
        assert!(read_bounded(&dir, 128).is_err());
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn invalid_windows_shortcuts_are_rejected() {
        for text in [
            "bad = F8",
            "04090409 = Ctrl+F12",
            "04090409 = Ctrl+Mac11",
            "e0010804=F2\nE0010804=F3",
            "04090409=F8\n04110411=F8",
        ] {
            assert!(parse(text).is_err(), "{text}");
            assert!(parse_in(text, Lang::En).is_err(), "{text}");
            assert!(parse_in(text, Lang::Ja).is_err(), "{text}");
        }
    }
}

#[cfg(test)]
#[test]
fn edit_does_not_retry_unrelated_conflicts() {
    let layout = Layout {
        handle: 0x04090409,
        name: "English".into(),
    };
    let original = "04090409=F7\n04110411=F8\n08040804=F9";
    let replacement = Shortcut::parse("F10").unwrap();
    let edited = patch(original, &layout, Some(replacement)).unwrap();
    let keys = parse(&edited).unwrap();
    let id = layout.id();
    assert_eq!(
        registration_targets(&keys, Some(&id)).collect::<Vec<_>>(),
        vec![(id.as_str(), replacement)]
    );
    assert_eq!(registration_targets(&keys, None).count(), 3);
    let cleared = parse(&patch(&edited, &layout, None).unwrap()).unwrap();
    assert_eq!(registration_targets(&cleared, Some(&id)).count(), 0);
    assert_eq!(registration_targets(&cleared, None).count(), 2);
}
