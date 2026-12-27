mod input;
mod recorder;
mod settings;
mod tray;

use crate::{
    config::{self, Layout},
    i18n,
};
use input::{Pending, Target};
use kotoha_core::{Lang, LangPref, Shortcut, ThemePref};
use recorder::{Action, Recorder};
use std::{
    cell::Cell,
    env,
    ffi::OsString,
    io, mem,
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    process::Command,
    ptr::{null, null_mut},
};
use tray::Tray;
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        System::{
            LibraryLoader::GetModuleHandleW, SystemInformation::GetSystemDirectoryW,
            Threading::CreateMutexW,
        },
        UI::{Input::KeyboardAndMouse::*, Shell::NIN_SELECT, WindowsAndMessaging::*},
    },
};

const SHOW_MENU: u32 = WM_APP + 2;
const REINSTALL: u32 = WM_APP + 3;
const VERIFY: usize = 1;
thread_local! { static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) }; }

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn alert(text: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(text).as_ptr(),
            w!("Kotoha"),
            MB_OK | MB_ICONWARNING | MB_SETFOREGROUND,
        );
    }
}

unsafe fn system_notepad(lang: Lang) -> Result<PathBuf, String> {
    let needed = GetSystemDirectoryW(null_mut(), 0);
    if needed == 0 {
        return Err(i18n::tr(lang).system_root_missing.to_owned());
    }
    let mut buf = vec![0u16; needed as usize];
    let len = GetSystemDirectoryW(buf.as_mut_ptr(), needed);
    if len == 0 || len >= needed {
        return Err(i18n::tr(lang).system_root_missing.to_owned());
    }
    Ok(PathBuf::from(OsString::from_wide(&buf[..len as usize])).join("notepad.exe"))
}

// Keep state owned by the outer message loop. Win32 may re-enter this procedure
// while a popup menu or a message box is visible.
unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_DESTROY => PostQuitMessage(0),
        tray::CALLBACK => {
            let event = lp as u32 & 0xffff;
            if matches!(event, NIN_SELECT | tray::KEY_SELECT | WM_CONTEXTMENU)
                || (lp >> 16 == 0 && matches!(event, WM_LBUTTONUP | WM_RBUTTONUP))
            {
                PostMessageW(hwnd, SHOW_MENU, wp, lp);
            }
        }
        m if m != 0 && m == TASKBAR_CREATED.get() => {
            PostMessageW(hwnd, REINSTALL, 0, 0);
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}

unsafe fn create_window(lang: Lang) -> Result<HWND, String> {
    TASKBAR_CREATED.set(RegisterWindowMessageW(w!("TaskbarCreated")));
    let class = WNDCLASSW {
        hInstance: GetModuleHandleW(null()),
        lpszClassName: w!("Kotoha.TrayWindow"),
        lpfnWndProc: Some(procedure),
        ..Default::default()
    };
    if RegisterClassW(&class) == 0 {
        return Err(i18n::register_class_failed(
            lang,
            io::Error::last_os_error(),
        ));
    }
    // A hidden top-level window receives Explorer's TaskbarCreated broadcast.
    let window = CreateWindowExW(
        WS_EX_TOOLWINDOW,
        class.lpszClassName,
        w!("Kotoha"),
        WS_POPUP,
        0,
        0,
        0,
        0,
        null_mut(),
        null_mut(),
        class.hInstance,
        null(),
    );
    if window.is_null() {
        return Err(i18n::create_tray_window_failed(
            lang,
            io::Error::last_os_error(),
        ));
    }
    Ok(window)
}

#[derive(Clone)]
struct Registration {
    id: i32,
    key: Shortcut,
    source: String,
}

enum Update<'a> {
    Startup,
    Reload,
    Edit {
        layout: &'a Layout,
        original: &'a str,
        candidate: Option<Shortcut>,
    },
}

struct App {
    window: HWND,
    tray: Tray,
    file: PathBuf,
    settings_file: PathBuf,
    lang_pref: LangPref,
    theme_pref: ThemePref,
    layouts: Vec<Layout>,
    hotkeys: Vec<Registration>,
    pending: Option<Pending>,
    recorder: Option<Recorder>,
    helper: Option<settings::Helper>,
    paused: bool,
}

impl App {
    unsafe fn start(window: HWND) -> Result<Self, String> {
        let sys_lang = i18n::system_lang();
        let dir = PathBuf::from(
            env::var_os("APPDATA").ok_or_else(|| i18n::tr(sys_lang).appdata_missing.to_owned())?,
        )
        .join("Kotoha");
        let settings_file = dir.join("settings.txt");
        let saved = i18n::load_settings(&settings_file);
        let active_lang = saved.lang.resolve(sys_lang);
        let file = dir.join("shortcuts.txt");
        let mut app = Self {
            window,
            tray: Tray::new(window, active_lang)?,
            file,
            settings_file,
            lang_pref: saved.lang,
            theme_pref: saved.theme,
            layouts: input::list(active_lang)?,
            hotkeys: Vec::new(),
            pending: None,
            recorder: None,
            helper: None,
            paused: false,
        };
        let first_run = !app.file.exists();
        if let Err(message) = app.configure(Update::Startup) {
            alert(&message);
        }
        // Only auto-open the sibling helper without user interaction when its
        // SHA-256 digest was bound into this executable at release build time.
        if first_run && settings::is_verified_build() && settings::available() {
            app.open_settings();
        }
        Ok(app)
    }

    pub(super) fn lang(&self) -> Lang {
        self.lang_pref.resolve(i18n::system_lang())
    }

    pub(super) unsafe fn set_lang_pref(&mut self, pref: LangPref) {
        if self.lang_pref == pref {
            return;
        }
        self.lang_pref = pref;
        let _ = i18n::save_settings(
            &self.settings_file,
            i18n::AppSettings {
                lang: self.lang_pref,
                theme: self.theme_pref,
            },
        );
        let active = self.lang();
        let _ = self.tray.install(active);
        if let Ok(updated) = input::list(active) {
            self.layouts = updated;
        }
    }

    pub(super) fn set_theme_pref(&mut self, pref: ThemePref) {
        if self.theme_pref == pref {
            return;
        }
        self.theme_pref = pref;
        let _ = i18n::save_settings(
            &self.settings_file,
            i18n::AppSettings {
                lang: self.lang_pref,
                theme: self.theme_pref,
            },
        );
    }

    fn ensure_file(&self) -> Result<bool, String> {
        let lang = self.lang();
        config::create_in(&self.file, &self.layouts, lang)
            .map_err(|e| i18n::create_config_failed(lang, &self.file, e))
    }

    fn read_config(&self) -> Result<String, String> {
        let lang = self.lang();
        config::read_bounded(&self.file, config::MAX_CONFIG_BYTES)
            .map_err(|e| i18n::read_config_failed(lang, &self.file, e))
    }

    unsafe fn pause(&mut self) {
        if !self.paused {
            self.paused = true;
            for key in &self.hotkeys {
                UnregisterHotKey(self.window, key.id);
            }
        }
    }

    unsafe fn resume(&mut self) -> Result<(), String> {
        if !self.paused {
            return Ok(());
        }
        self.paused = false;
        let mut failed = Vec::new();
        self.hotkeys.retain(|r| {
            if RegisterHotKey(self.window, r.id, r.key.modifiers | MOD_NOREPEAT, r.key.key) == 0 {
                failed.push(r.key.to_string());
                return false;
            }
            true
        });
        if failed.is_empty() {
            Ok(())
        } else {
            Err(i18n::resume_hotkeys_failed(self.lang(), &failed))
        }
    }

    unsafe fn configure(&mut self, update: Update<'_>) -> Result<(), String> {
        self.resume()?;
        let lang = self.lang();
        let tr = i18n::tr(lang);
        let startup = matches!(update, Update::Startup);
        let (created, text) = match update {
            Update::Edit {
                layout,
                original,
                candidate,
            } => (false, config::patch_in(original, layout, candidate, lang)?),
            _ => (self.ensure_file()?, self.read_config()?),
        };
        let bindings =
            config::parse_in(&text, lang).map_err(|why| i18n::config_not_applied(lang, &why))?;
        // A single edit must not retry unrelated failed registrations or
        // apply other changes made in the text editor before an explicit reload.
        let edited = match update {
            Update::Edit { layout, .. } => Some(layout.id()),
            _ => None,
        };
        let mut next: Vec<Registration> = self
            .hotkeys
            .iter()
            .filter(|r| edited.as_ref().is_some_and(|id| *id != r.source))
            .cloned()
            .collect();
        let mut failures = Vec::new();
        let mut unavailable = Vec::new();
        for (source, key) in config::registration_targets(&bindings, edited.as_deref()) {
            if let Some(other) = next.iter().find(|r| r.key == key) {
                // The file may no longer match the active registrations.
                failures.push(i18n::key_already_used(
                    lang,
                    &key.to_string(),
                    &other.source,
                ));
                break;
            }
            let Some(layout) = self.layouts.iter().find(|l| l.id() == source) else {
                unavailable.push(source);
                continue;
            };
            // Keep unchanged keys registered, including keys that move between
            // sources. Acquire all new keys before releasing any existing one.
            let id = if let Some(old) = self.hotkeys.iter().find(|reg| reg.key == key) {
                old.id
            } else {
                let Some(id) =
                    (1..=0xbfff).find(|&i| !self.hotkeys.iter().chain(&next).any(|r| r.id == i))
                else {
                    failures.push(tr.too_many_hotkeys.to_owned());
                    break;
                };
                if RegisterHotKey(self.window, id, key.modifiers | MOD_NOREPEAT, key.key) == 0 {
                    failures.push(format!(
                        "{}  {key}  ·  {}",
                        layout.name,
                        io::Error::last_os_error()
                    ));
                    continue;
                }
                id
            };
            next.push(Registration {
                id,
                key,
                source: source.to_owned(),
            });
        }

        // Reserve new hotkeys first. On a conflict or a write failure, release
        // just those reservations and keep the previous bindings active.
        let mut write_error = None;
        if let Update::Edit { original, .. } = update {
            if failures.is_empty() {
                write_error = config::save_in(&self.file, original, &text, lang).err();
            }
        }
        let rollback = write_error.is_some() || (!startup && !failures.is_empty());
        if !rollback {
            mem::swap(&mut next, &mut self.hotkeys);
        }
        for old in next {
            if !self.hotkeys.iter().any(|r| r.id == old.id) {
                UnregisterHotKey(self.window, old.id);
            }
        }
        if let Some(e) = write_error {
            return Err(i18n::unchanged_on_write_error(lang, e));
        }
        if !failures.is_empty() {
            let state = if rollback {
                tr.kept_existing_hotkeys
            } else {
                tr.other_hotkeys_active
            };
            return Err(i18n::hotkeys_occupied(lang, state, &failures.join("\n")));
        }
        if !unavailable.is_empty() {
            self.tray.notice(
                tr.notice_missing_sources_title,
                &i18n::skipped_missing_sources(lang, &unavailable),
                true,
            );
        } else if self.helper.is_some()
            || (created && settings::is_verified_build() && settings::available())
        {
            // The helper already shows inline feedback.
        } else if created {
            self.tray
                .notice(tr.notice_running_title, tr.notice_running_body, false);
        } else if let Update::Edit {
            layout, candidate, ..
        } = update
        {
            let label = candidate
                .map(|k| k.to_string())
                .unwrap_or_else(|| tr.label_cleared.into());
            self.tray.notice(
                tr.notice_saved_title,
                &format!("{}  ·  {label}", layout.name),
                false,
            );
        } else if !startup {
            self.tray.notice(
                tr.notice_reloaded_title,
                &i18n::active_hotkeys_count(lang, self.hotkeys.len()),
                false,
            );
        }
        Ok(())
    }

    fn edit(&self) -> Result<(), String> {
        let lang = self.lang();
        self.ensure_file()?;
        config::add_missing(&self.file, &self.layouts)
            .map_err(|e| i18n::add_missing_failed(lang, e))?;
        let notepad = unsafe { system_notepad(lang)? };
        Command::new(notepad)
            .arg(&self.file)
            .spawn()
            .map_err(|e| i18n::notepad_launch_failed(lang, &self.file, e))?;
        Ok(())
    }

    unsafe fn switch(&mut self, target: Option<Target>, index: usize, restore: bool) {
        KillTimer(self.window, VERIFY);
        self.pending = None;
        let Some(layout) = self.layouts.get(index) else {
            return;
        };
        let lang = self.lang();
        let tr = i18n::tr(lang);
        let result = target
            .ok_or_else(|| tr.focus_target_first.to_string())
            .and_then(|t| t.request(layout, restore, lang));
        match result {
            Ok(pending) => {
                if SetTimer(self.window, VERIFY, 600, None) != 0 {
                    self.pending = Some(pending);
                } else {
                    self.tray
                        .notice(tr.notice_requested_title, tr.notice_requested_body, true);
                }
            }
            Err(e) => self.tray.notice(tr.notice_switch_failed_title, &e, true),
        }
    }

    unsafe fn show_menu(&mut self, wp: WPARAM, lp: LPARAM) {
        if let Some(recorder) = &self.recorder {
            recorder.raise();
            return;
        }
        let lang = self.lang();
        let prior = Target::before_menu();
        let current = prior.map(|t| t.layout());
        let mut position = POINT {
            x: wp as i16 as i32,
            y: (wp >> 16) as i16 as i32,
        };
        if lp >> 16 == 0 || (position.x == -1 && position.y == -1) {
            GetCursorPos(&mut position);
        }
        if let Ok(updated) = input::list(lang) {
            self.layouts = updated;
        }
        let choice = self.tray.menu(
            &self.layouts,
            current,
            &self.hotkeys,
            self.lang_pref,
            self.theme_pref,
            lang,
            position,
        );
        match choice {
            tray::SETTINGS => self.open_settings(),
            tray::EDIT => {
                if let Err(e) = self.edit() {
                    alert(&e);
                }
            }
            tray::RELOAD => {
                if let Err(e) = self.configure(Update::Reload) {
                    alert(&e);
                }
                self.sync_settings("", "");
            }
            tray::EXIT => PostQuitMessage(0),
            id if (tray::FIRST_LANG..tray::FIRST_LANG + LangPref::ALL.len()).contains(&id) => {
                let pref = LangPref::ALL[id - tray::FIRST_LANG];
                self.set_lang_pref(pref);
                self.sync_settings("", "");
            }
            id if (tray::FIRST_THEME..tray::FIRST_THEME + ThemePref::ALL.len()).contains(&id) => {
                let pref = ThemePref::ALL[id - tray::FIRST_THEME];
                self.set_theme_pref(pref);
                self.sync_settings("", "");
            }
            id if id >= tray::FIRST_RECORD => {
                if let Some(layout) = self.layouts.get(id - tray::FIRST_RECORD) {
                    let result = self
                        .ensure_file()
                        .and_then(|_| self.read_config())
                        .and_then(|text| Recorder::open(layout.clone(), text, lang));
                    match result {
                        Ok(dialog) => self.recorder = Some(dialog),
                        Err(e) => alert(&format!("{e}\n\n{}", i18n::tr(lang).check_config_suffix)),
                    }
                }
            }
            id if id >= tray::FIRST_LAYOUT => self.switch(prior, id - tray::FIRST_LAYOUT, true),
            _ => (),
        }
    }

    unsafe fn run(&mut self) -> Result<(), String> {
        let _tracker = input::ForegroundTracker::start();
        let mut msg = MSG::default();
        loop {
            // Also drain after modal menus, which can dispatch the wake message
            // inside their nested loop before this outer loop sees it.
            self.poll_settings();
            match GetMessageW(&mut msg, null_mut(), 0, 0) {
                0 => return Ok(()),
                -1 => return Err(io::Error::last_os_error().to_string()),
                _ => (),
            }
            if let Some(dialog) = &mut self.recorder {
                match dialog.handle(&msg) {
                    Action::Pass => (),
                    Action::Handled => continue,
                    Action::Cancel => {
                        self.recorder = None;
                        continue;
                    }
                    Action::Save => {
                        if let Some(dialog) = self.recorder.take() {
                            if let Err(e) = self.configure(Update::Edit {
                                layout: &dialog.layout,
                                original: &dialog.original,
                                candidate: dialog.candidate,
                            }) {
                                dialog.error(&e);
                                self.recorder = Some(dialog);
                            }
                            self.sync_settings("", "");
                        }
                        continue;
                    }
                }
            }
            match msg.message {
                SHOW_MENU => self.show_menu(msg.wParam, msg.lParam),
                REINSTALL => self.tray.install(self.lang())?,
                settings::WAKE => continue,
                WM_HOTKEY if !self.paused => {
                    if let Some(reg) = self.hotkeys.iter().find(|r| r.id == msg.wParam as i32) {
                        if let Some(index) = self.layouts.iter().position(|l| l.id() == reg.source)
                        {
                            self.switch(Target::foreground(), index, false);
                        } else {
                            let tr = i18n::tr(self.lang());
                            self.tray.notice(
                                tr.notice_source_unavailable_title,
                                tr.notice_source_unavailable_body,
                                true,
                            );
                        }
                    }
                }
                WM_TIMER if msg.wParam == VERIFY => {
                    KillTimer(self.window, VERIFY);
                    if let Some(change) = self.pending.take() {
                        let current = change.current_layout();
                        if current != 0 {
                            self.sync_active_layout(current);
                        }
                        if current != change.expected {
                            let lang = self.lang();
                            self.tray.notice(
                                i18n::tr(lang).notice_unconfirmed_title,
                                &i18n::unconfirmed_switch_body(lang, &change.label),
                                true,
                            );
                        }
                    }
                }
                WM_TIMER if msg.wParam == settings::TIMEOUT => {
                    self.on_settings_timeout();
                }
                _ => {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        unsafe {
            KillTimer(self.window, VERIFY);
            KillTimer(self.window, settings::TIMEOUT);
            for key in &self.hotkeys {
                UnregisterHotKey(self.window, key.id);
            }
        }
    }
}

pub fn run() {
    let sys_lang = i18n::system_lang();
    let pref = env::var_os("APPDATA")
        .map(|dir| {
            i18n::load_settings(&PathBuf::from(dir).join("Kotoha").join("settings.txt")).lang
        })
        .unwrap_or(LangPref::Auto);
    let lang = pref.resolve(sys_lang);
    unsafe {
        let mutex = CreateMutexW(null(), 0, w!("Local\\Kotoha.InputSwitcher"));
        if mutex.is_null() {
            alert(&i18n::mutex_check_failed(lang, io::Error::last_os_error()));
            return;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            MessageBoxW(
                null_mut(),
                wide(i18n::tr(lang).already_running).as_ptr(),
                w!("Kotoha"),
                MB_OK | MB_ICONINFORMATION,
            );
        } else {
            let result = create_window(lang).and_then(|window| {
                let result = App::start(window).and_then(|mut app| app.run());
                if IsWindow(window) != 0 {
                    DestroyWindow(window);
                }
                result
            });
            if let Err(error) = result {
                alert(&error);
            }
        }
        CloseHandle(mutex);
    }
}
