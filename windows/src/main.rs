#![cfg_attr(windows, windows_subsystem = "windows")]

mod i18n;

#[cfg(windows)]
mod app;

#[cfg(windows)]
fn main() {
    app::run();
}

#[cfg(not(windows))]
fn main() {
    let lang = i18n::system_lang();
    eprintln!("{}", i18n::tr(lang).windows_only);
}

#[cfg(any(windows, test))]
mod config;

#[cfg(any(windows, test))]
mod protocol;

#[cfg(any(windows, test))]
mod sha256;
