use crate::i18n::strings;
use gpui_kit::Keystroke;
use kotoha_core::{Lang, Shortcut};

#[cfg(target_os = "macos")]
pub mod mac {
    use block2::RcBlock;
    use objc2::{rc::Retained, runtime::AnyObject};
    use objc2_app_kit::{
        NSEvent, NSEventMask, NSEventModifierFlags as Flags, NSF1FunctionKey, NSF20FunctionKey,
    };
    use std::ptr::{NonNull, null_mut};

    #[derive(Debug, PartialEq)]
    pub enum Key {
        Cancel,
        Clear,
        Invalid,
        Set(u16, u32),
    }

    fn classify(code: u16, flags: Flags, function_key: bool) -> Key {
        let required = Flags::Command | Flags::Control | Flags::Option;
        if !flags.intersects(required | Flags::Shift) {
            match code {
                53 => return Key::Cancel,
                51 | 117 => return Key::Clear,
                _ => {}
            }
        }
        if !flags.intersects(required) && !function_key {
            return Key::Invalid;
        }
        Key::Set(code, (flags & (required | Flags::Shift)).bits() as u32)
    }

    #[test]
    fn native_shortcuts_keep_their_physical_keys() {
        for code in [12, 15, 33] {
            // Command-Q, Command-R and JIS Command-@
            assert_eq!(
                classify(code, Flags::Command, false),
                Key::Set(code, 0x100000)
            );
        }
        assert_eq!(
            classify(19, Flags::Command | Flags::Shift, false),
            Key::Set(19, 0x120000)
        );
        assert_eq!(classify(53, Flags::empty(), false), Key::Cancel);
        assert_eq!(classify(51, Flags::empty(), false), Key::Clear);
        assert_eq!(classify(19, Flags::Shift, false), Key::Invalid);
        assert_eq!(classify(122, Flags::Function, true), Key::Set(122, 0));
    }

    pub struct Monitor(Retained<AnyObject>);

    impl Monitor {
        // AppKit checks menu equivalents before GPUI sees a keydown. Intercept
        // only this helper's own events for the duration of one recording.
        pub fn start(tx: async_channel::Sender<Key>) -> Option<Self> {
            let handler = RcBlock::new(move |ptr: NonNull<NSEvent>| {
                // SAFETY: AppKit lends a keydown event for this callback only.
                let event = unsafe { ptr.as_ref() };
                if !event.isARepeat() {
                    let function_key = event.charactersIgnoringModifiers().is_some_and(|s| {
                        s.length() == 1
                            && (NSF1FunctionKey..=NSF20FunctionKey)
                                .contains(&u32::from(s.characterAtIndex(0)))
                    });
                    let _ = tx.try_send(classify(
                        event.keyCode(),
                        event.modifierFlags(),
                        function_key,
                    ));
                }
                null_mut::<NSEvent>()
            });
            // SAFETY: the handler always returns null to consume the event.
            unsafe {
                NSEvent::addLocalMonitorForEventsMatchingMask_handler(
                    NSEventMask::KeyDown,
                    &handler,
                )
            }
            .map(Self)
        }
    }

    impl Drop for Monitor {
        fn drop(&mut self) {
            // SAFETY: the owned monitor token is removed exactly once.
            unsafe { NSEvent::removeMonitor(&self.0) }
        }
    }
}

// GPUI folds Shift into some printable characters. Read the same UI thread's
// virtual-key state during keydown, without guessing a layout from the glyph.
#[cfg(any(windows, test))]
fn printable_key(state: &[u8; 256], lang: Lang) -> Result<Shortcut, String> {
    let down = |vk: usize| state[vk] & 0x80 != 0;
    let mut pressed = (0x30..=0x39)
        .chain(0x41..=0x5a)
        .chain(0x60..=0x6f)
        .chain(0xba..=0xc0)
        .chain(0xdb..=0xdf)
        .chain([0xe2])
        .filter(|&vk| down(vk));
    let error = || strings(lang).win_modifier_required.to_string();
    let key = pressed.next().ok_or_else(error)?;
    if pressed.next().is_some() {
        return Err(error());
    }
    let modifiers = u32::from(down(0x12))
        | (u32::from(down(0x11)) << 1)
        | (u32::from(down(0x10)) << 2)
        | (u32::from(down(0x5b) || down(0x5c)) << 3);
    Shortcut::new_in(key as u32, modifiers, lang).map_err(|_| error())
}

pub fn parse(stroke: &Keystroke, mac: bool, lang: Lang) -> Result<Shortcut, String> {
    let tr = strings(lang);
    let lower = stroke.key.to_ascii_lowercase();
    #[cfg(windows)]
    if !mac && lower.chars().count() == 1 && lower != " " {
        let mut state = [0u8; 256];
        // SAFETY: GetKeyboardState writes exactly 256 bytes to our local array.
        if unsafe {
            windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyboardState(state.as_mut_ptr())
        } == 0
        {
            return Err(tr.win_modifier_required.into());
        }
        return printable_key(&state, lang);
    }
    let key = match lower.as_str() {
        " " => "Space",
        "insert" if mac => return Err(tr.mac_unsupported_key.into()),
        "f12" if !mac => return Err(tr.win_reserved_f12.into()),
        name => name,
    };
    let mut pieces = Vec::new();
    let flags = stroke.modifiers;
    if flags.control {
        pieces.push("Ctrl");
    }
    if flags.alt {
        pieces.push("Alt");
    }
    if flags.shift {
        pieces.push("Shift");
    }
    if flags.platform {
        pieces.push("Win");
    }
    pieces.push(key);
    Shortcut::parse_in(&pieces.join("+"), lang).map_err(|_| {
        if mac {
            tr.mac_modifier_required.into()
        } else {
            tr.win_modifier_required.into()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::Modifiers;
    #[test]
    fn order_scope_and_localized_errors() {
        let mut k = Keystroke {
            key: "E".into(),
            modifiers: Modifiers {
                shift: true,
                platform: true,
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(
            parse(&k, true, Lang::ZhHans).unwrap().to_string(),
            "Shift+Win+E"
        );
        k.modifiers.shift = false;
        k.key = "@".into();
        assert!(parse(&k, true, Lang::Ja).is_err());
        k.modifiers = Modifiers::default();
        k.key = "+".into();
        assert!(parse(&k, true, Lang::En).unwrap_err().contains("⌘"));
        k.key = "x".into();
        assert!(parse(&k, true, Lang::Ja).unwrap_err().contains("F1–F20"));
        k.key = "f12".into();
        assert!(parse(&k, false, Lang::En).is_err() && parse(&k, true, Lang::En).is_ok());
    }

    #[test]
    fn same_glyph_different_virtual_keys() {
        let read = |keys: &[usize]| {
            let mut state = [0u8; 256];
            for &key in keys {
                state[key] = 0x80;
            }
            printable_key(&state, Lang::En).map(|k| k.to_string())
        };
        // Ctrl+@ on JIS and US keyboards.
        assert_eq!(read(&[0x11, 0xc0]).unwrap(), "Ctrl+Grave");
        assert_eq!(read(&[0x11, 0x10, 0x32]).unwrap(), "Ctrl+Shift+2");
        assert_eq!(read(&[0x11, 0x6b]).unwrap(), "Ctrl+NumAdd");
        assert!(read(&[0x11, 0x32, 0xc0]).is_err());
        assert!(read(&[0x10, 0x32]).is_err());
    }
}
