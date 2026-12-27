//! A modeless dialog integrated into the tray's message loop. Only keystrokes
//! delivered to the focused dialog and Kotoha's own WM_HOTKEY are candidates.
use super::{wide, Layout, Shortcut};
use crate::i18n;
use kotoha_core::Lang;
use std::ptr::{null, null_mut};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, SystemServices::*},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

const COMMAND: u32 = WM_APP + 8;
const CLEAR: i32 = 3;
const VALUE: i32 = 4;
const HINT: i32 = 5;

// Standard DLGTEMPLATE followed by menu, window class, caption and font.
// The empty dialog gets its controls below, in DPI-scaled dialog units.
#[repr(C, align(4))]
struct Template {
    header: DLGTEMPLATE,
    empty: [u16; 3],
    point_size: u16,
    font: [u16; 9],
}

unsafe extern "system" fn callback(hwnd: HWND, msg: u32, wp: WPARAM, _: LPARAM) -> isize {
    match msg {
        WM_COMMAND => PostMessageW(hwnd, COMMAND, wp & 0xffff, 0) as isize,
        WM_CLOSE => PostMessageW(hwnd, COMMAND, IDCANCEL as usize, 0) as isize,
        _ => 0,
    }
}

pub enum Action {
    Pass,
    Handled,
    Cancel,
    Save,
}

pub struct Recorder {
    window: HWND,
    lang: Lang,
    pub layout: Layout,
    pub original: String,
    pub candidate: Option<Shortcut>,
}

impl Recorder {
    pub unsafe fn open(layout: Layout, original: String, lang: Lang) -> Result<Self, String> {
        let tr = i18n::tr(lang);
        let current = crate::config::parse_in(&original, lang)?.get(&layout.id());
        let template = Template {
            header: DLGTEMPLATE {
                style: WS_POPUP
                    | WS_CAPTION
                    | WS_SYSMENU
                    | (DS_CENTER | DS_MODALFRAME | DS_SETFONT) as u32,
                cx: 260,
                cy: 140,
                ..Default::default()
            },
            empty: [0; 3],
            point_size: 10,
            font: wide("Segoe UI").try_into().unwrap(),
        };
        let instance = GetModuleHandleW(null());
        let hwnd = CreateDialogIndirectParamW(
            instance,
            std::ptr::addr_of!(template).cast(),
            null_mut(),
            Some(callback),
            0,
        );
        if hwnd.is_null() {
            return Err(i18n::recorder_open_failed(
                lang,
                std::io::Error::last_os_error(),
            ));
        }
        let dialog = Self {
            window: hwnd,
            lang,
            layout,
            original,
            candidate: current,
        };
        SetWindowTextW(hwnd, wide(tr.recorder_title).as_ptr());
        let font = SendMessageW(hwnd, WM_GETFONT, 0, 0);
        let control = |id: i32, title: &str, style: u32, left, top, right, bottom| {
            let mut rect = RECT {
                left,
                top,
                right,
                bottom,
            };
            MapDialogRect(hwnd, &mut rect);
            let button = (1..=CLEAR).contains(&id);
            let child = CreateWindowExW(
                0,
                if button { w!("BUTTON") } else { w!("STATIC") },
                wide(title).as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                hwnd,
                id as HMENU,
                instance,
                null(),
            );
            if child.is_null() {
                return Err(tr.recorder_control_failed.to_string());
            }
            SendMessageW(child, WM_SETFONT, font as usize, 1);
            Ok(())
        };
        let label = SS_CENTER | SS_NOPREFIX;
        control(
            6,
            &dialog.layout.name,
            label | SS_ENDELLIPSIS,
            12,
            11,
            248,
            25,
        )?;
        control(
            7,
            &i18n::recorder_current_label(lang, &caption(current, lang)),
            label,
            12,
            27,
            248,
            41,
        )?;
        control(
            VALUE,
            tr.recorder_press_keys,
            label | SS_CENTERIMAGE | SS_SUNKEN,
            16,
            44,
            244,
            74,
        )?;
        control(HINT, tr.recorder_hint_idle, label, 10, 82, 250, 108)?;
        control(
            IDOK,
            tr.recorder_save,
            WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
            139,
            111,
            189,
            130,
        )?;
        control(IDCANCEL, tr.recorder_cancel, WS_TABSTOP, 194, 111, 244, 130)?;
        control(CLEAR, tr.recorder_clear, WS_TABSTOP, 16, 111, 66, 130)?;
        SendMessageW(hwnd, DM_SETDEFID, IDOK as usize, 0);
        dialog.raise();
        dialog.wait_for_input();
        Ok(dialog)
    }

    pub unsafe fn raise(&self) {
        ShowWindow(self.window, SW_SHOW);
        SetForegroundWindow(self.window);
    }

    pub unsafe fn error(&self, text: &str) {
        MessageBoxW(
            self.window,
            wide(text).as_ptr(),
            wide(i18n::tr(self.lang).recorder_save_failed_title).as_ptr(),
            MB_ICONWARNING | MB_OK,
        );
    }

    unsafe fn wait_for_input(&self) {
        SetFocus(self.window);
        EnableWindow(GetDlgItem(self.window, IDOK), 0);
        SetDlgItemTextW(
            self.window,
            VALUE,
            wide(i18n::tr(self.lang).recorder_press_keys).as_ptr(),
        );
    }

    unsafe fn record(&mut self, key: Option<Shortcut>) -> Action {
        let tr = i18n::tr(self.lang);
        self.candidate = key;
        SetDlgItemTextW(self.window, VALUE, wide(&caption(key, self.lang)).as_ptr());
        let hint = if key.is_some() {
            tr.recorder_hint_enter
        } else {
            tr.recorder_hint_clear
        };
        SetDlgItemTextW(self.window, HINT, wide(hint).as_ptr());
        EnableWindow(GetDlgItem(self.window, IDOK), 1);
        SetFocus(GetDlgItem(self.window, IDOK));
        Action::Handled
    }

    pub unsafe fn handle(&mut self, msg: &MSG) -> Action {
        let local = msg.hwnd == self.window || IsChild(self.window, msg.hwnd) != 0;
        if msg.message == COMMAND && msg.hwnd == self.window {
            return match msg.wParam as i32 {
                IDOK if IsWindowEnabled(GetDlgItem(self.window, IDOK)) != 0 => Action::Save,
                IDCANCEL => Action::Cancel,
                CLEAR => self.record(None),
                _ => Action::Handled,
            };
        }
        if GetForegroundWindow() == self.window {
            let (key, modifiers) = if msg.message == WM_HOTKEY {
                ((msg.lParam >> 16) as u16, msg.lParam as u32 & 0xf)
            } else if local && matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN) {
                (msg.wParam as u16, modifier_state())
            } else {
                return self.navigate(msg, local);
            };
            match key {
                VK_ESCAPE => return Action::Cancel,
                VK_CONTROL | VK_SHIFT | VK_MENU | VK_LWIN | VK_RWIN => return Action::Handled,
                VK_BACK | VK_DELETE if modifiers == 0 => return self.record(None),
                VK_TAB if modifiers & !MOD_SHIFT == 0 => return self.navigate(msg, local),
                VK_RETURN | VK_SPACE if modifiers == 0 => return self.navigate(msg, local),
                VK_F4 if modifiers == MOD_ALT => return Action::Cancel,
                _ => (),
            }
            let result = if key == VK_F12 {
                Err(i18n::tr(self.lang).recorder_reserved_f12.to_owned())
            } else {
                Shortcut::new_in(key.into(), modifiers, self.lang)
            };
            return match result {
                Ok(shortcut) => self.record(Some(shortcut)),
                Err(reason) => {
                    self.wait_for_input();
                    SetDlgItemTextW(self.window, HINT, wide(&reason).as_ptr());
                    Action::Handled
                }
            };
        }
        self.navigate(msg, local)
    }

    unsafe fn navigate(&self, msg: &MSG, local: bool) -> Action {
        if local && IsDialogMessageW(self.window, msg) != 0 {
            Action::Handled
        } else {
            Action::Pass
        }
    }
}

fn caption(key: Option<Shortcut>, lang: Lang) -> String {
    key.map(|k| k.to_string().replace('+', " + "))
        .unwrap_or_else(|| i18n::tr(lang).recorder_unset.into())
}

unsafe fn modifier_state() -> u32 {
    [
        (VK_CONTROL, MOD_CONTROL),
        (VK_MENU, MOD_ALT),
        (VK_SHIFT, MOD_SHIFT),
        (VK_LWIN, MOD_WIN),
        (VK_RWIN, MOD_WIN),
    ]
    .iter()
    .filter(|(vk, _)| GetKeyState(i32::from(*vk)) < 0)
    .fold(0, |mask, (_, bit)| mask | bit)
}

impl Drop for Recorder {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.window);
        }
    }
}
