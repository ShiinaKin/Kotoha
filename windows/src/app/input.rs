use super::{wide, Layout};
use crate::i18n;
use kotoha_core::Lang;
use std::{cell::Cell, mem::size_of, ptr::null_mut};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Globalization::{GetLocaleInfoW, LOCALE_SLOCALIZEDDISPLAYNAME},
        System::{Registry::*, Threading::GetCurrentProcessId},
        UI::{
            Accessibility::*,
            Input::{Ime::ImmGetDescriptionW, KeyboardAndMouse::*},
            WindowsAndMessaging::*,
        },
    },
};

fn from_wide(text: &[u16]) -> String {
    String::from_utf16_lossy(text.split(|&c| c == 0).next().unwrap_or_default())
}

// Query only display metadata. Never activate a layout to discover its name.
unsafe fn name(hkl: HKL, ui_lang: Lang) -> String {
    let id = hkl as u32;
    let lang = id & 0xffff;
    let device = id >> 16;
    let mut buf = [0u16; 256];
    let locale_len = GetLocaleInfoW(
        lang,
        LOCALE_SLOCALIZEDDISPLAYNAME,
        buf.as_mut_ptr(),
        buf.len() as i32,
    );
    let language = if locale_len > 0 {
        from_wide(&buf[..(locale_len as usize).min(buf.len())])
    } else {
        i18n::fallback_source_name(ui_lang, id)
    };
    buf.fill(0);
    let imm_len = ImmGetDescriptionW(hkl, buf.as_mut_ptr(), buf.len() as u32);
    let description = if imm_len > 0 {
        from_wide(&buf[..(imm_len as usize).min(buf.len())])
    } else {
        buf.fill(0);
        // Ordinary keyboards use 0000xxxx. Legacy IMEs use their complete E... ID.
        let klid = if device & 0xf000 == 0xe000 {
            id
        } else {
            device
        };
        let subkey = wide(&format!(
            r"SYSTEM\CurrentControlSet\Control\Keyboard Layouts\{klid:08X}"
        ));
        let mut size = std::mem::size_of_val(&buf) as u32;
        if RegGetValueW(
            HKEY_LOCAL_MACHINE,
            subkey.as_ptr(),
            w!("Layout Text"),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        ) == ERROR_SUCCESS
        {
            let units = ((size as usize) / size_of::<u16>()).min(buf.len());
            from_wide(&buf[..units])
        } else {
            String::new()
        }
    };
    if description.is_empty() || description == language {
        language
    } else {
        format!("{language} · {description}")
    }
}

pub unsafe fn list(lang: Lang) -> Result<Vec<Layout>, String> {
    let tr = i18n::tr(lang);
    let count = GetKeyboardLayoutList(0, null_mut());
    if count <= 0 {
        return Err(tr.list_read_failed.into());
    }
    let mut handles = vec![null_mut(); count as usize];
    let written = GetKeyboardLayoutList(count, handles.as_mut_ptr());
    if written <= 0 {
        return Err(tr.list_changed_reload.into());
    }
    handles.truncate(written as usize);
    let mut layouts: Vec<Layout> = Vec::new();
    for hkl in handles {
        if !hkl.is_null() && !layouts.iter().any(|l| l.handle as u32 == hkl as u32) {
            layouts.push(Layout {
                handle: hkl as isize,
                name: name(hkl, lang),
            });
        }
    }
    let labels: Vec<_> = layouts.iter().map(|l| l.name.clone()).collect();
    for layout in &mut layouts {
        if labels.iter().filter(|&n| n == &layout.name).count() > 1 {
            layout.name = format!("{} · {}", layout.name, layout.id());
        }
    }
    Ok(layouts)
}

#[derive(Clone, Copy)]
pub struct Target {
    window: HWND,
    thread: u32,
}

impl Target {
    unsafe fn capture(window: HWND) -> Option<Self> {
        if window.is_null() || IsWindowVisible(window) == 0 || IsIconic(window) != 0 {
            return None;
        }
        let mut pid = 0;
        let thread = GetWindowThreadProcessId(window, &mut pid);
        if thread == 0 || pid == GetCurrentProcessId() {
            return None;
        }
        let mut class = [0u16; 128];
        let class_len = GetClassNameW(window, class.as_mut_ptr(), class.len() as i32);
        let slice = &class[..(class_len.max(0) as usize).min(class.len())];
        match from_wide(slice).as_str() {
            "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "NotifyIconOverflowWindow"
            | "TopLevelWindowForOverflowXamlIsland"
            | "Progman"
            | "WorkerW" => None,
            _ => Some(Self { window, thread }),
        }
    }

    pub unsafe fn foreground() -> Option<Self> {
        Self::capture(GetForegroundWindow())
    }

    pub unsafe fn before_menu() -> Option<Self> {
        Self::foreground().or_else(|| {
            let prior = LAST.get()?;
            Self::capture(prior.window).filter(|t| t.thread == prior.thread)
        })
    }

    pub unsafe fn layout(self) -> isize {
        GetKeyboardLayout(self.thread) as isize
    }

    pub unsafe fn request(
        self,
        layout: &Layout,
        restore: bool,
        lang: Lang,
    ) -> Result<Pending, String> {
        let tr = i18n::tr(lang);
        if GetWindowThreadProcessId(self.window, null_mut()) != self.thread {
            return Err(tr.target_closed.into());
        }
        if restore && GetForegroundWindow() != self.window {
            SetForegroundWindow(self.window);
            // Activation can complete asynchronously on another GUI thread.
            // Synchronize with it only after a tray choice, never on a hotkey.
            SendMessageTimeoutW(
                self.window,
                WM_NULL,
                0,
                0,
                SMTO_ABORTIFHUNG,
                200,
                null_mut(),
            );
        }
        if GetForegroundWindow() != self.window {
            return Err(tr.target_return_failed.into());
        }
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        let focus = if GetGUIThreadInfo(self.thread, &mut info) != 0 && !info.hwndFocus.is_null() {
            info.hwndFocus
        } else {
            self.window
        };
        let thread = GetWindowThreadProcessId(focus, null_mut());
        if thread == 0 || GetForegroundWindow() != self.window {
            return Err(tr.focus_changed.into());
        }
        // WM_INPUTLANGCHANGEREQUEST is a posted message. A successful PostMessage
        // only confirms queuing. Keep the complete HKL and check the recipient later.
        if PostMessageW(focus, WM_INPUTLANGCHANGEREQUEST, 0, layout.handle) == 0 {
            return Err(i18n::post_switch_failed(
                lang,
                std::io::Error::last_os_error(),
            ));
        }
        Ok(Pending {
            thread,
            expected: layout.handle,
            label: layout.name.clone(),
        })
    }
}

pub struct Pending {
    thread: u32,
    pub(super) expected: isize,
    pub label: String,
}

impl Pending {
    pub unsafe fn current_layout(&self) -> isize {
        GetKeyboardLayout(self.thread) as isize
    }
}

// Clicking a tray icon can activate Explorer before delivering the callback.
// Remember only the most recent application window and its thread, never text
// or keystrokes. OUTOFCONTEXT delivers foreground events to this UI thread.
thread_local! { static LAST: Cell<Option<Target>> = const { Cell::new(None) }; }

unsafe extern "system" fn foreground_changed(
    _: HWINEVENTHOOK,
    _: u32,
    window: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if let Some(target) = Target::capture(window) {
        LAST.set(Some(target));
    }
}

pub struct ForegroundTracker(HWINEVENTHOOK);

impl ForegroundTracker {
    pub unsafe fn start() -> Self {
        LAST.set(Target::foreground());
        Self(SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            null_mut(),
            Some(foreground_changed),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        ))
    }
}

impl Drop for ForegroundTracker {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                UnhookWinEvent(self.0);
            }
        }
    }
}
