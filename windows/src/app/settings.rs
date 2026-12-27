use super::{input, App, Target, Update};
use crate::{
    config, i18n,
    protocol::{self, Request},
    sha256,
};
use kotoha_core::{Lang, Shortcut};
use std::{
    env,
    fs::{File, OpenOptions},
    io::{self, BufReader, Write},
    os::windows::{fs::OpenOptionsExt, process::CommandExt},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, Sender},
    thread,
};
use windows_sys::Win32::{
    Foundation::HWND,
    System::Threading::CREATE_NO_WINDOW,
    UI::WindowsAndMessaging::{
        AllowSetForegroundWindow, KillTimer, PostMessageW, PostQuitMessage, SetTimer, WM_APP,
    },
};

pub const TIMEOUT: usize = 2;
pub const WAKE: u32 = WM_APP + 9;
const STARTUP_TIMEOUT_MS: u32 = 12_000;
const FILE_SHARE_READ_ONLY: u32 = 1;
const MAX_HELPER_BYTES: u64 = 64 * 1024 * 1024;
const EXPECTED_SHA256: Option<&str> = option_env!("KOTOHA_SETTINGS_SHA256");

pub const fn is_verified_build() -> bool {
    EXPECTED_SHA256.is_some()
}

fn executable() -> io::Result<PathBuf> {
    Ok(env::current_exe()?.with_file_name("kotoha-settings.exe"))
}

pub fn available() -> bool {
    executable().is_ok_and(|path| path.is_file())
}

/// Open the helper executable with `FILE_SHARE_READ` only (denying concurrent
/// writes/renames) and verify its SHA-256 digest when bound at build time.
/// Keep the returned `File` alive across `Command::spawn` to prevent TOCTOU.
fn open_verified_executable(lang: Lang) -> io::Result<(PathBuf, File)> {
    let path = executable()?;
    let file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ_ONLY)
        .open(&path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > MAX_HELPER_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            i18n::tr(lang).settings_integrity_failed,
        ));
    }
    if let Some(expected) = EXPECTED_SHA256 {
        let actual = sha256::hex(&sha256::digest_reader(&file, MAX_HELPER_BYTES)?);
        if !actual.eq_ignore_ascii_case(expected.trim()) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                i18n::tr(lang).settings_integrity_failed,
            ));
        }
    }
    Ok((path, file))
}

enum Event {
    Command(Request),
    Closed,
}

pub struct Helper {
    outgoing: Sender<String>,
    incoming: Receiver<Event>,
    child: Child,
    ready: bool,
}

impl Helper {
    fn start(hwnd: HWND, lang: Lang) -> io::Result<Self> {
        let (exe_path, _locked_image) = open_verified_executable(lang)?;
        let mut child = Command::new(&exe_path)
            .arg("--host")
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        drop(_locked_image);
        let mut input = child.stdin.take().unwrap();
        let output = child.stdout.take().unwrap();
        let (outgoing, writes) = mpsc::channel::<String>();
        let (events, incoming) = mpsc::channel();
        let window = hwnd as isize;
        let wake = move |event| {
            if events.send(event).is_ok() {
                unsafe {
                    PostMessageW(window as HWND, WAKE, 0, 0);
                }
            }
        };
        // Never wait for a helper read/write on the Win32 message thread.
        let closed = wake.clone();
        thread::spawn(move || {
            for text in writes {
                if input
                    .write_all(text.as_bytes())
                    .and_then(|_| input.flush())
                    .is_err()
                {
                    closed(Event::Closed);
                    break;
                }
            }
            // Dropping stdin tells the helper to quit when the tray exits.
        });
        thread::spawn(move || {
            let mut reader = BufReader::new(output);
            let mut buf = Vec::new();
            while let Ok(Some(maybe_line)) = protocol::read_bounded_line(&mut reader, &mut buf) {
                if let Some(line) = maybe_line {
                    if let Some(request) = protocol::parse(&line) {
                        wake(Event::Command(request));
                    }
                }
            }
            wake(Event::Closed);
        });
        Ok(Self {
            outgoing,
            incoming,
            child,
            ready: false,
        })
    }
}

impl App {
    pub(super) unsafe fn open_settings(&mut self) {
        let lang = self.lang();
        if let Some(helper) = &self.helper {
            AllowSetForegroundWindow(helper.child.id());
            let _ = helper.outgoing.send("focus\n".into());
        } else {
            match Helper::start(self.window, lang) {
                Ok(helper) => {
                    self.helper = Some(helper);
                    SetTimer(self.window, TIMEOUT, STARTUP_TIMEOUT_MS, None);
                }
                Err(e) => {
                    self.tray.notice(
                        i18n::tr(lang).settings_open_failed_title,
                        &i18n::settings_open_failed_body(lang, e),
                        true,
                    );
                    return;
                }
            }
        }
        self.sync_settings("", "");
    }

    pub(super) unsafe fn on_settings_timeout(&mut self) {
        KillTimer(self.window, TIMEOUT);
        if self.helper.as_ref().is_some_and(|h| !h.ready) {
            if let Some(mut helper) = self.helper.take() {
                let _ = helper.child.kill();
                let _ = helper.child.wait();
            }
            let tr = i18n::tr(self.lang());
            if let Err(e) = self.resume() {
                self.tray.notice(tr.settings_partial_failed_title, &e, true);
            }
            self.tray.notice(
                tr.settings_launch_failed_title,
                tr.settings_launch_failed_body,
                true,
            );
        }
    }

    // Use the receiving thread's HKL, even if focus moved during verification.
    // Do not clear feedback or read the config file on every hotkey press.
    pub(super) fn sync_active_layout(&self, handle: isize) {
        if let Some(helper) = &self.helper {
            let _ = helper
                .outgoing
                .send(format!("active\t{:08X}\n", handle as u32));
        }
    }

    pub(super) unsafe fn sync_settings(&self, tone: &str, message: &str) {
        let Some(helper) = &self.helper else { return };
        let lang = self.lang();
        let keys = self
            .read_config()
            .and_then(|text| config::parse_in(&text, lang));
        let (tone, message) = match &keys {
            Err(e) => ("error", e.as_str()),
            Ok(_) => (tone, message),
        };
        let text = protocol::snapshot(
            &self.layouts,
            keys.as_ref().ok(),
            |id| self.hotkeys.iter().find(|r| r.source == id).map(|r| r.key),
            Target::before_menu().map(|t| t.layout()),
            self.lang_pref,
            lang,
            self.theme_pref,
            tone,
            message,
        );
        let _ = helper.outgoing.send(text);
    }

    pub(super) unsafe fn poll_settings(&mut self) {
        while let Some(event) = self
            .helper
            .as_ref()
            .and_then(|h| h.incoming.try_recv().ok())
        {
            match event {
                Event::Closed => {
                    KillTimer(self.window, TIMEOUT);
                    let helper = self.helper.take().unwrap();
                    let tr = i18n::tr(self.lang());
                    if let Err(e) = self.resume() {
                        self.tray.notice(tr.settings_partial_failed_title, &e, true);
                    }
                    if !helper.ready {
                        self.tray.notice(
                            tr.settings_launch_failed_title,
                            tr.settings_launch_failed_body,
                            true,
                        );
                    }
                    return;
                }
                Event::Command(request) => match self.command(request) {
                    Ok((tone, msg)) => self.sync_settings(tone, msg),
                    Err(e) => self.sync_settings("error", &e),
                },
            }
        }
    }

    unsafe fn command(&mut self, request: Request) -> Result<(&'static str, &'static str), String> {
        let lang = self.lang();
        let tr = i18n::tr(lang);
        match request {
            Request::Ready => {
                KillTimer(self.window, TIMEOUT);
                self.helper.as_mut().unwrap().ready = true;
            }
            Request::Record(id) => {
                if !self.layouts.iter().any(|layout| layout.id() == id) {
                    self.resume()?;
                    return Err(tr.settings_source_removed.into());
                }
                self.pause();
            }
            Request::Cancel => self.resume()?,
            Request::Change(id, canonical) => {
                // Always finish recording, including rejected or malformed edits.
                self.resume()?;
                let candidate = canonical
                    .as_deref()
                    .map(|text| Shortcut::parse_in(text, lang))
                    .transpose()?;
                let layout = self
                    .layouts
                    .iter()
                    .find(|l| l.id() == id)
                    .ok_or(tr.settings_source_removed)?
                    .clone();
                let original = self.read_config()?;
                self.configure(Update::Edit {
                    layout: &layout,
                    original: &original,
                    candidate,
                })?;
                return Ok((
                    "ok",
                    if candidate.is_some() {
                        tr.settings_saved
                    } else {
                        tr.settings_cleared
                    },
                ));
            }
            Request::Language(pref) => {
                self.resume()?;
                self.set_lang_pref(pref);
            }
            Request::Theme(pref) => {
                self.resume()?;
                self.set_theme_pref(pref);
            }
            Request::Refresh => {
                self.resume()?;
                self.layouts = input::list(lang)?;
                self.configure(Update::Reload)?;
                return Ok(("ok", tr.settings_refreshed));
            }
            Request::Invalid => {
                self.resume()?;
                return Err(tr.settings_invalid_format.into());
            }
            Request::Unsupported => return Err(tr.settings_unsupported.into()),
            Request::Quit => PostQuitMessage(0),
        }
        Ok(("", ""))
    }
}
