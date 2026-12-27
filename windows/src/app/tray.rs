use super::{wide, Layout, Registration};
use crate::i18n::{self, encode_utf16_fixed};
use kotoha_core::{Lang, LangPref, ThemePref};
use std::{mem::size_of, ptr::null};
use windows_sys::Win32::{
    Foundation::*,
    UI::{Shell::*, WindowsAndMessaging::*},
};

pub const CALLBACK: u32 = WM_APP + 1;
pub const EDIT: usize = 1;
pub const RELOAD: usize = 2;
pub const EXIT: usize = 3;
pub const SETTINGS: usize = 4;
pub const FIRST_LANG: usize = 50;
pub const FIRST_THEME: usize = 60;
pub const FIRST_LAYOUT: usize = 100;
pub const FIRST_RECORD: usize = 0x4000;
pub const KEY_SELECT: u32 = NIN_SELECT | NINF_KEY;

pub struct Tray {
    window: HWND,
    icon: HICON,
}

impl Tray {
    pub unsafe fn new(window: HWND, lang: Lang) -> Result<Self, String> {
        // CreateIconFromResourceEx requires a DWORD-aligned image.
        const PNG: &[u8] = include_bytes!("../../tray.png");
        #[repr(align(4))]
        struct Aligned([u8; PNG.len()]);
        static IMAGE: Aligned = Aligned(*include_bytes!("../../tray.png"));
        let icon = CreateIconFromResourceEx(
            IMAGE.0.as_ptr(),
            PNG.len() as u32,
            1,
            0x30000,
            32,
            32,
            LR_DEFAULTCOLOR,
        );
        if icon.is_null() {
            return Err(i18n::load_icon_failed(
                lang,
                std::io::Error::last_os_error(),
            ));
        }
        let tray = Self { window, icon };
        tray.install(lang)?;
        Ok(tray)
    }

    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window,
            uID: 1,
            ..Default::default()
        }
    }

    pub unsafe fn install(&self, lang: Lang) -> Result<(), String> {
        let tr = i18n::tr(lang);
        let mut data = self.data();
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        data.uCallbackMessage = CALLBACK;
        data.hIcon = self.icon;
        data.szTip = encode_utf16_fixed(tr.tray_tip);
        if Shell_NotifyIconW(NIM_ADD, &data) == 0 && Shell_NotifyIconW(NIM_MODIFY, &data) == 0 {
            return Err(tr.tray_add_failed.into());
        }
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        Shell_NotifyIconW(NIM_SETVERSION, &data);
        Ok(())
    }

    pub unsafe fn notice(&self, title: &str, message: &str, warning: bool) {
        let mut data = self.data();
        data.uFlags = NIF_INFO;
        data.szInfoTitle = encode_utf16_fixed(title);
        data.szInfo = encode_utf16_fixed(message);
        data.dwInfoFlags = NIIF_NOSOUND | if warning { NIIF_WARNING } else { NIIF_INFO };
        Shell_NotifyIconW(NIM_MODIFY, &data);
    }

    pub unsafe fn menu(
        &self,
        layouts: &[Layout],
        active: Option<isize>,
        hotkeys: &[Registration],
        lang_pref: LangPref,
        theme_pref: ThemePref,
        lang: Lang,
        position: POINT,
    ) -> usize {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return 0;
        }
        let tr = i18n::tr(lang);
        let item = |flags: u32, id: usize, title: &str| -> i32 {
            AppendMenuW(menu, flags, id, wide(title).as_ptr())
        };
        let _ = item(MF_GRAYED, 0, tr.menu_header);
        let _ = item(MF_SEPARATOR, 0, "");
        let settings = CreatePopupMenu();
        for (i, layout) in layouts.iter().enumerate() {
            let mut caption = layout.name.replace('&', "&&");
            if let Some(reg) = hotkeys.iter().find(|r| r.source == layout.id()) {
                caption.push_str(&format!("\t{}", reg.key));
            }
            let checked = if Some(layout.handle) == active {
                MF_CHECKED
            } else {
                MF_UNCHECKED
            };
            let _ = item(checked, FIRST_LAYOUT + i, &caption);
            if !settings.is_null() {
                AppendMenuW(
                    settings,
                    MF_STRING,
                    FIRST_RECORD + i,
                    wide(&caption).as_ptr(),
                );
            }
        }
        let _ = item(MF_SEPARATOR, 0, "");
        if super::settings::available() {
            let _ = item(MF_STRING, SETTINGS, tr.menu_settings);
        }
        if !settings.is_null() && item(MF_POPUP, settings as usize, tr.menu_record) == 0 {
            DestroyMenu(settings);
        }
        let lang_menu = CreatePopupMenu();
        if !lang_menu.is_null() {
            for (i, pref) in LangPref::ALL.into_iter().enumerate() {
                let flags = if pref == lang_pref {
                    MF_STRING | MF_CHECKED
                } else {
                    MF_STRING | MF_UNCHECKED
                };
                AppendMenuW(
                    lang_menu,
                    flags,
                    FIRST_LANG + i,
                    wide(i18n::pref_menu_label(pref, lang)).as_ptr(),
                );
            }
            if item(MF_POPUP, lang_menu as usize, tr.menu_language) == 0 {
                DestroyMenu(lang_menu);
            }
        }
        let theme_menu = CreatePopupMenu();
        if !theme_menu.is_null() {
            for (i, pref) in ThemePref::ALL.into_iter().enumerate() {
                let flags = if pref == theme_pref {
                    MF_STRING | MF_CHECKED
                } else {
                    MF_STRING | MF_UNCHECKED
                };
                AppendMenuW(
                    theme_menu,
                    flags,
                    FIRST_THEME + i,
                    wide(i18n::theme_menu_label(pref, lang)).as_ptr(),
                );
            }
            if item(MF_POPUP, theme_menu as usize, tr.menu_theme) == 0 {
                DestroyMenu(theme_menu);
            }
        }
        let _ = item(MF_STRING, EDIT, tr.menu_edit);
        let _ = item(MF_STRING, RELOAD, tr.menu_reload);
        let _ = item(MF_SEPARATOR, 0, "");
        let _ = item(MF_STRING, EXIT, tr.menu_exit);
        SetForegroundWindow(self.window);
        let choice = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
            position.x,
            position.y,
            0,
            self.window,
            null(),
        );
        PostMessageW(self.window, WM_NULL, 0, 0);
        DestroyMenu(menu);
        if choice == 0 {
            Shell_NotifyIconW(NIM_SETFOCUS, &self.data());
        }
        choice as usize
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.data());
            DestroyIcon(self.icon);
        }
    }
}
