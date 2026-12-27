#![cfg_attr(not(windows), allow(dead_code))]

use kotoha_core::{Lang, LangPref, ThemePref};
#[cfg(any(windows, test))]
use std::{io, path::Path};

#[cfg(windows)]
pub fn system_lang() -> Lang {
    let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
    lang_from_win_langid(id)
}

#[cfg(not(windows))]
pub fn system_lang() -> Lang {
    std::env::var("LANG")
        .ok()
        .map(|s| Lang::from_tag(&s))
        .unwrap_or(Lang::En)
}

pub const fn lang_from_win_langid(id: u16) -> Lang {
    match id & 0x3ff {
        0x04 => Lang::ZhHans,
        0x11 => Lang::Ja,
        _ => Lang::En,
    }
}

/// Encode UTF-8 into a fixed-size NUL-terminated UTF-16 buffer without leaving
/// an unpaired trailing high surrogate (`0xD800..=0xDBFF`) on truncation.
pub fn encode_utf16_fixed<const N: usize>(s: &str) -> [u16; N] {
    let mut data = [0u16; N];
    if N <= 1 {
        return data;
    }
    let mut len = 0;
    for ch in s.encode_utf16().take(N - 1) {
        data[len] = ch;
        len += 1;
    }
    if len > 0 && (0xD800..=0xDBFF).contains(&data[len - 1]) {
        data[len - 1] = 0;
    }
    data
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct AppSettings {
    pub lang: LangPref,
    pub theme: ThemePref,
}

pub fn parse_settings(text: &str) -> AppSettings {
    let mut settings = AppSettings::default();
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            let key = key.trim();
            if key.eq_ignore_ascii_case("language") {
                if let Some(pref) = LangPref::parse(value) {
                    settings.lang = pref;
                }
            } else if key.eq_ignore_ascii_case("theme") {
                if let Some(pref) = ThemePref::parse(value) {
                    settings.theme = pref;
                }
            }
        }
    }
    settings
}

pub fn format_settings(settings: AppSettings) -> String {
    format!(
        "language = {}\r\ntheme = {}\r\n",
        settings.lang.as_code(),
        settings.theme.as_code()
    )
}

#[cfg(any(windows, test))]
pub fn load_settings(path: &Path) -> AppSettings {
    crate::config::read_bounded(path, 8 * 1024)
        .map(|text| parse_settings(&text))
        .unwrap_or_default()
}

#[cfg(any(windows, test))]
pub fn save_settings(path: &Path, settings: AppSettings) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    crate::config::write_atomic(path, None, &format_settings(settings))
}

#[derive(Clone, Copy)]
pub struct WinStrings {
    #[cfg_attr(windows, allow(dead_code))]
    pub windows_only: &'static str,
    pub tray_tip: &'static str,
    pub tray_add_failed: &'static str,
    pub menu_header: &'static str,
    pub menu_settings: &'static str,
    pub menu_record: &'static str,
    pub menu_language: &'static str,
    pub menu_lang_auto: &'static str,
    pub menu_theme: &'static str,
    pub menu_theme_auto: &'static str,
    pub menu_theme_light: &'static str,
    pub menu_theme_dark: &'static str,
    pub menu_edit: &'static str,
    pub menu_reload: &'static str,
    pub menu_exit: &'static str,
    pub problem_unregistered: &'static str,
    pub problem_pending: &'static str,
    pub config_concurrent_edit: &'static str,
    pub config_header: &'static str,
    pub appdata_missing: &'static str,
    pub system_root_missing: &'static str,
    pub too_many_hotkeys: &'static str,
    pub kept_existing_hotkeys: &'static str,
    pub other_hotkeys_active: &'static str,
    pub notice_missing_sources_title: &'static str,
    pub notice_running_title: &'static str,
    pub notice_running_body: &'static str,
    pub notice_saved_title: &'static str,
    pub label_cleared: &'static str,
    pub notice_reloaded_title: &'static str,
    pub focus_target_first: &'static str,
    pub notice_requested_title: &'static str,
    pub notice_requested_body: &'static str,
    pub notice_switch_failed_title: &'static str,
    pub check_config_suffix: &'static str,
    pub notice_source_unavailable_title: &'static str,
    pub notice_source_unavailable_body: &'static str,
    pub notice_unconfirmed_title: &'static str,
    pub already_running: &'static str,
    pub list_read_failed: &'static str,
    pub list_changed_reload: &'static str,
    pub target_closed: &'static str,
    pub target_return_failed: &'static str,
    pub focus_changed: &'static str,
    pub recorder_title: &'static str,
    pub recorder_control_failed: &'static str,
    pub recorder_press_keys: &'static str,
    pub recorder_hint_idle: &'static str,
    pub recorder_save: &'static str,
    pub recorder_cancel: &'static str,
    pub recorder_clear: &'static str,
    pub recorder_save_failed_title: &'static str,
    pub recorder_hint_enter: &'static str,
    pub recorder_hint_clear: &'static str,
    pub recorder_reserved_f12: &'static str,
    pub recorder_unset: &'static str,
    pub settings_open_failed_title: &'static str,
    pub settings_integrity_failed: &'static str,
    pub settings_partial_failed_title: &'static str,
    pub settings_launch_failed_title: &'static str,
    pub settings_launch_failed_body: &'static str,
    pub settings_source_removed: &'static str,
    pub settings_saved: &'static str,
    pub settings_cleared: &'static str,
    pub settings_refreshed: &'static str,
    pub settings_invalid_format: &'static str,
    pub settings_unsupported: &'static str,
}

const ZH: WinStrings = WinStrings {
    windows_only: "Kotoha.exe 仅用于 Windows。",
    tray_tip: "Kotoha · 输入法快捷键",
    tray_add_failed: "无法添加托盘图标，请在 Windows 资源管理器就绪后再试。",
    menu_header: "Kotoha  ·  输入法",
    menu_settings: "设置…(&P)",
    menu_record: "设置快捷键(&S)",
    menu_language: "界面语言(&L)",
    menu_lang_auto: "跟随系统",
    menu_theme: "外观主题(&T)",
    menu_theme_auto: "跟随系统",
    menu_theme_light: "浅色",
    menu_theme_dark: "深色",
    menu_edit: "编辑配置文件…(&E)",
    menu_reload: "重新加载(&R)",
    menu_exit: "退出 Kotoha(&X)",
    problem_unregistered: "未注册",
    problem_pending: "未生效",
    config_concurrent_edit: "配置文件已更改，请取消并重新打开设置。",
    config_header: concat!(
        "\u{feff}# Kotoha · Windows 输入法快捷键\r\n",
        "# 保留左侧 ID，修改右侧按键。留空可停用，整行注释以 # 开头。\r\n",
        "# 例如 Ctrl+Alt+K 或 F8。避开应用常用快捷键和系统保留的 F12。\r\n",
        "# 使用 UTF-8 保存，然后点击托盘图标，选择“重新加载”。\r\n",
    ),
    appdata_missing: "无法找到 AppData 目录。",
    system_root_missing: "无法找到 Windows 系统目录。",
    too_many_hotkeys: "快捷键数量过多。",
    kept_existing_hotkeys: "已保留原有快捷键。",
    other_hotkeys_active: "其他可用快捷键已启用。",
    notice_missing_sources_title: "有输入源未安装",
    notice_running_title: "Kotoha 正在运行",
    notice_running_body: "点击托盘图标，选择“设置快捷键”并选取输入法，即可录制新的组合键。",
    notice_saved_title: "快捷键已保存",
    label_cleared: "已清除",
    notice_reloaded_title: "已重新加载",
    focus_target_first: "请先将光标置于要切换输入法的窗口中。",
    notice_requested_title: "已请求切换",
    notice_requested_body: "无法确认目标窗口的输入法，请检查系统语言栏。",
    notice_switch_failed_title: "未能切换输入法",
    check_config_suffix: "请检查配置文件。",
    notice_source_unavailable_title: "输入源不可用",
    notice_source_unavailable_body: "请检查 Windows 语言设置，然后重新加载。",
    notice_unconfirmed_title: "未确认切换",
    already_running: "Kotoha 已在运行，请点击任务栏中的托盘图标。",
    list_read_failed: "未能读取 Windows 输入源列表。请在语言设置中确认已添加键盘。",
    list_changed_reload: "输入源列表已变化，请重新加载。",
    target_closed: "原窗口已关闭，请重新选择目标窗口。",
    target_return_failed: "未能返回原窗口，请在目标应用中使用快捷键。",
    focus_changed: "焦点已变化，请重试。",
    recorder_title: "设置快捷键  ·  Kotoha",
    recorder_control_failed: "无法初始化快捷键设置控件。",
    recorder_press_keys: "请按下新的组合键",
    recorder_hint_idle: "例如 Ctrl + Alt + K 或 F8。按 Esc 取消。",
    recorder_save: "保存",
    recorder_cancel: "取消",
    recorder_clear: "清除",
    recorder_save_failed_title: "未能保存快捷键",
    recorder_hint_enter: "按 Enter 保存，或继续输入其他组合键。",
    recorder_hint_clear: "保存后将取消这个输入源的快捷键。",
    recorder_reserved_f12: "Windows 保留了 F12，请改用其他按键。",
    recorder_unset: "未设置",
    settings_open_failed_title: "未能打开设置",
    settings_integrity_failed: "kotoha-settings.exe 完整性校验未通过，请重新安装完整的 Kotoha。",
    settings_partial_failed_title: "部分快捷键不可用",
    settings_launch_failed_title: "设置窗口未能启动",
    settings_launch_failed_body: "请使用托盘菜单中的“设置快捷键”。",
    settings_source_removed: "输入源已移除，请刷新列表。",
    settings_saved: "快捷键已保存",
    settings_cleared: "快捷键已清除",
    settings_refreshed: "已刷新输入源和快捷键",
    settings_invalid_format: "快捷键格式无效，请重新录制。",
    settings_unsupported: "Windows 不支持此选项。",
};

const EN: WinStrings = WinStrings {
    windows_only: "Kotoha.exe is for Windows only.",
    tray_tip: "Kotoha · Input Source Shortcuts",
    tray_add_failed: "Could not add tray icon. Try again after Explorer is ready.",
    menu_header: "Kotoha  ·  Input Sources",
    menu_settings: "&Settings…",
    menu_record: "Record &Shortcut",
    menu_language: "&Language",
    menu_lang_auto: "Auto (System)",
    menu_theme: "&Appearance",
    menu_theme_auto: "Auto (System)",
    menu_theme_light: "Light",
    menu_theme_dark: "Dark",
    menu_edit: "&Edit Config File…",
    menu_reload: "&Reload",
    menu_exit: "E&xit Kotoha",
    problem_unregistered: "Unregistered",
    problem_pending: "Pending",
    config_concurrent_edit: "Configuration changed on disk. Reopen Settings and try again.",
    config_header: concat!(
        "\u{feff}# Kotoha · Windows Input Source Shortcuts\r\n",
        "# Keep the 8-digit HKL ID on the left and edit the shortcut on the right.\r\n",
        "# Leave blank to disable; lines starting with # are comments (avoid F12).\r\n",
        "# Save as UTF-8, then click the tray icon and choose Reload.\r\n",
    ),
    appdata_missing: "Could not locate the AppData directory.",
    system_root_missing: "Could not locate the Windows system directory.",
    too_many_hotkeys: "Too many shortcuts configured.",
    kept_existing_hotkeys: "Existing shortcuts were kept.",
    other_hotkeys_active: "Other valid shortcuts remain active.",
    notice_missing_sources_title: "Missing input sources",
    notice_running_title: "Kotoha is running",
    notice_running_body: "Click the tray icon and choose Record Shortcut to bind an input source.",
    notice_saved_title: "Shortcut saved",
    label_cleared: "Cleared",
    notice_reloaded_title: "Reloaded",
    focus_target_first: "Focus the window whose input source you want to switch first.",
    notice_requested_title: "Switch requested",
    notice_requested_body: "Could not verify the target window's input source.",
    notice_switch_failed_title: "Could not switch input source",
    check_config_suffix: "Check the configuration file.",
    notice_source_unavailable_title: "Input source unavailable",
    notice_source_unavailable_body: "Check Windows language settings and reload.",
    notice_unconfirmed_title: "Switch unconfirmed",
    already_running: "Kotoha is already running. Check the system tray icon.",
    list_read_failed: "Could not read Windows input sources. Ensure a keyboard is installed.",
    list_changed_reload: "Input source list changed. Reload and try again.",
    target_closed: "Target window closed. Select a window and try again.",
    target_return_failed: "Could not restore focus to the target window; use the hotkey directly.",
    focus_changed: "Window focus changed. Try again.",
    recorder_title: "Record Shortcut  ·  Kotoha",
    recorder_control_failed: "Could not initialize shortcut recorder controls.",
    recorder_press_keys: "Press a new shortcut",
    recorder_hint_idle: "Example: Ctrl + Alt + K or F8. Press Esc to cancel.",
    recorder_save: "Save",
    recorder_cancel: "Cancel",
    recorder_clear: "Clear",
    recorder_save_failed_title: "Could not save shortcut",
    recorder_hint_enter: "Press Enter to save, or press another combination.",
    recorder_hint_clear: "Saving will remove the shortcut for this input source.",
    recorder_reserved_f12: "F12 is reserved by Windows. Choose another key.",
    recorder_unset: "None",
    settings_open_failed_title: "Could not open Settings",
    settings_integrity_failed:
        "kotoha-settings.exe failed integrity verification. Reinstall Kotoha.",
    settings_partial_failed_title: "Some shortcuts are unavailable",
    settings_launch_failed_title: "Settings window failed to start",
    settings_launch_failed_body: "Use Record Shortcut in the tray menu instead.",
    settings_source_removed: "Input source was removed. Refresh the list.",
    settings_saved: "Shortcut saved",
    settings_cleared: "Shortcut cleared",
    settings_refreshed: "Refreshed input sources and shortcuts",
    settings_invalid_format: "Invalid shortcut format. Record again.",
    settings_unsupported: "This option is not supported on Windows.",
};

const JA: WinStrings = WinStrings {
    windows_only: "Kotoha.exe は Windows 専用です。",
    tray_tip: "Kotoha · 入力ソース ショートカット",
    tray_add_failed: "トレイアイコンを追加できません。エクスプローラー起動後に再試行してください。",
    menu_header: "Kotoha  ·  入力ソース",
    menu_settings: "設定(&P)…",
    menu_record: "ショートカット設定(&S)",
    menu_language: "表示言語(&L)",
    menu_lang_auto: "自動（システム）",
    menu_theme: "外観(&T)",
    menu_theme_auto: "自動（システム）",
    menu_theme_light: "ライト",
    menu_theme_dark: "ダーク",
    menu_edit: "設定ファイルを編集(&E)…",
    menu_reload: "再読み込み(&R)",
    menu_exit: "Kotoha を終了(&X)",
    problem_unregistered: "未登録",
    problem_pending: "未反映",
    config_concurrent_edit: "設定ファイルが変更されています。設定を開き直してください。",
    config_header: concat!(
        "\u{feff}# Kotoha · Windows 入力ソース ショートカット\r\n",
        "# 左側の ID は残し、右側のキーを編集します。空欄で無効、# で始まる行はコメントです。\r\n",
        "# 例: Ctrl+Alt+K または F8（システム予約の F12 は避けてください）。\r\n",
        "# UTF-8 で保存し、トレイアイコンから「再読み込み」を選択してください。\r\n",
    ),
    appdata_missing: "AppData フォルダーが見つかりません。",
    system_root_missing: "Windows システムフォルダーが見つかりません。",
    too_many_hotkeys: "ショートカット数が上限を超えています。",
    kept_existing_hotkeys: "既存のショートカットを保持しました。",
    other_hotkeys_active: "他の有効なショートカットは登録されました。",
    notice_missing_sources_title: "未インストールの入力ソース",
    notice_running_title: "Kotoha は実行中です",
    notice_running_body: "トレイアイコンから「ショートカット設定」を選んでキーを記録できます。",
    notice_saved_title: "ショートカットを保存しました",
    label_cleared: "解除済み",
    notice_reloaded_title: "再読み込み完了",
    focus_target_first: "切り替えるウィンドウにカーソルを置いてください。",
    notice_requested_title: "切替を要求しました",
    notice_requested_body: "対象ウィンドウの入力ソースを確認できませんでした。",
    notice_switch_failed_title: "入力ソースを切り替えられません",
    check_config_suffix: "設定ファイルを確認してください。",
    notice_source_unavailable_title: "入力ソースが使用できません",
    notice_source_unavailable_body: "Windows の言語設定を確認して再読み込みしてください。",
    notice_unconfirmed_title: "切替未確認",
    already_running:
        "Kotoha はすでに実行中です。タスクバーのトレイアイコンをクリックしてください。",
    list_read_failed: "Windows の入力ソース一覧を取得できませんでした。",
    list_changed_reload: "入力ソース一覧が変更されました。再読み込みしてください。",
    target_closed: "元のウィンドウが閉じられました。",
    target_return_failed:
        "元のウィンドウに戻れませんでした。直接ショートカットを使用してください。",
    focus_changed: "フォーカスが移動しました。再試行してください。",
    recorder_title: "ショートカット設定  ·  Kotoha",
    recorder_control_failed: "ショートカット設定コントロールを初期化できませんでした。",
    recorder_press_keys: "新しいキーの組み合わせを押してください",
    recorder_hint_idle: "例: Ctrl + Alt + K または F8。Esc でキャンセル。",
    recorder_save: "保存",
    recorder_cancel: "キャンセル",
    recorder_clear: "消去",
    recorder_save_failed_title: "ショートカットを保存できません",
    recorder_hint_enter: "Enter で保存、または別のキーを押してください。",
    recorder_hint_clear: "保存するとこの入力ソースのショートカットを解除します。",
    recorder_reserved_f12: "F12 は Windows の予約キーです。別のキーを使用してください。",
    recorder_unset: "未設定",
    settings_open_failed_title: "設定を開けませんでした",
    settings_integrity_failed:
        "kotoha-settings.exe の整合性検証に失敗しました。再インストールしてください。",
    settings_partial_failed_title: "一部のショートカットが使用できません",
    settings_launch_failed_title: "設定ウィンドウを起動できませんでした",
    settings_launch_failed_body: "トレイメニューの「ショートカット設定」を使用してください。",
    settings_source_removed: "入力ソースが削除されました。一覧を更新してください。",
    settings_saved: "ショートカットを保存しました",
    settings_cleared: "ショートカットを消去しました",
    settings_refreshed: "入力ソースとショートカットを更新しました",
    settings_invalid_format: "ショートカット形式が無効です。もう一度記録してください。",
    settings_unsupported: "このオプションは Windows ではサポートされていません。",
};

pub const fn tr(lang: Lang) -> &'static WinStrings {
    match lang {
        Lang::ZhHans => &ZH,
        Lang::En => &EN,
        Lang::Ja => &JA,
    }
}

pub fn pref_menu_label(pref: LangPref, lang: Lang) -> &'static str {
    match pref {
        LangPref::Auto => tr(lang).menu_lang_auto,
        LangPref::ZhHans => "简体中文",
        LangPref::En => "English",
        LangPref::Ja => "日本語",
    }
}

pub fn theme_menu_label(pref: ThemePref, lang: Lang) -> &'static str {
    let tr = tr(lang);
    match pref {
        ThemePref::Auto => tr.menu_theme_auto,
        ThemePref::Light => tr.menu_theme_light,
        ThemePref::Dark => tr.menu_theme_dark,
    }
}

pub fn not_hex_id(lang: Lang, id: &str) -> String {
    match lang {
        Lang::ZhHans => format!("“{id}”不是 8 位十六进制输入源 ID。"),
        Lang::En => format!("\"{id}\" is not an 8-digit hex input source ID."),
        Lang::Ja => format!("「{id}」は 8 桁の 16 進入力ソース ID ではありません。"),
    }
}

pub fn f12_reserved_for(lang: Lang, id: &str) -> String {
    match lang {
        Lang::ZhHans => format!("{id} 使用了 Windows 为调试保留的 F12。"),
        Lang::En => format!("{id} uses F12, which Windows reserves for debugging."),
        Lang::Ja => format!("{id} は Windows が予約している F12 を使用しています。"),
    }
}

pub fn mac_only_key(lang: Lang, id: &str, key: impl std::fmt::Display) -> String {
    match lang {
        Lang::ZhHans => format!("{id} 的 {key} 只适用于 Mac。"),
        Lang::En => format!("{key} on {id} is only available on Mac."),
        Lang::Ja => format!("{id} の {key} は Mac 専用キーです。"),
    }
}

pub fn key_already_used(lang: Lang, value: &str, other: &str) -> String {
    match lang {
        Lang::ZhHans => format!("{value} 已用于输入源 {other}。请先清除原快捷键。"),
        Lang::En => format!("{value} is already assigned to {other}. Clear it first."),
        Lang::Ja => format!("{value} は入力ソース {other} で使用中です。先に解除してください。"),
    }
}

pub fn register_class_failed(lang: Lang, err: impl std::fmt::Display) -> String {
    match lang {
        Lang::ZhHans => format!("无法注册窗口类。\n{err}"),
        Lang::En => format!("Could not register window class.\n{err}"),
        Lang::Ja => format!("ウィンドウクラスを登録できませんでした。\n{err}"),
    }
}

pub fn create_tray_window_failed(lang: Lang, err: impl std::fmt::Display) -> String {
    match lang {
        Lang::ZhHans => format!("无法创建托盘窗口。\n{err}"),
        Lang::En => format!("Could not create tray window.\n{err}"),
        Lang::Ja => format!("トレイウィンドウを作成できませんでした。\n{err}"),
    }
}

pub fn load_icon_failed(lang: Lang, err: impl std::fmt::Display) -> String {
    match lang {
        Lang::ZhHans => format!("无法载入图标。\n{err}"),
        Lang::En => format!("Could not load tray icon.\n{err}"),
        Lang::Ja => format!("アイコンを読み込めませんでした。\n{err}"),
    }
}

#[cfg(any(windows, test))]
pub fn create_config_failed(lang: Lang, path: &Path, err: impl std::fmt::Display) -> String {
    match lang {
        Lang::ZhHans => format!("无法创建配置文件。\n{}\n{err}", path.display()),
        Lang::En => format!(
            "Could not create configuration file.\n{}\n{err}",
            path.display()
        ),
        Lang::Ja => format!(
            "設定ファイルを作成できませんでした。\n{}\n{err}",
            path.display()
        ),
    }
}

#[cfg(any(windows, test))]
pub fn read_config_failed(lang: Lang, path: &Path, err: impl std::fmt::Display) -> String {
    match lang {
        Lang::ZhHans => format!(
            "请检查配置文件并使用 UTF-8 保存。\n{}\n{err}",
            path.display()
        ),
        Lang::En => format!(
            "Check the configuration file and save as UTF-8.\n{}\n{err}",
            path.display()
        ),
        Lang::Ja => format!(
            "設定ファイルを確認し、UTF-8 で保存してください。\n{}\n{err}",
            path.display()
        ),
    }
}

pub fn resume_hotkeys_failed(lang: Lang, keys: &[String]) -> String {
    match lang {
        Lang::ZhHans => format!("无法恢复 {}，请检查快捷键冲突后刷新。", keys.join("、")),
        Lang::En => format!(
            "Could not restore {}. Check for conflicts and refresh.",
            keys.join(", ")
        ),
        Lang::Ja => format!(
            "{} を復元できませんでした。競合を確認して更新してください。",
            keys.join("、")
        ),
    }
}

pub fn config_not_applied(lang: Lang, why: &str) -> String {
    match lang {
        Lang::ZhHans => format!("配置未生效。\n{why}\n\n请编辑配置文件并重新加载。"),
        Lang::En => format!("Configuration not applied.\n{why}\n\nEdit the file and reload."),
        Lang::Ja => {
            format!("設定を適用できませんでした。\n{why}\n\n編集して再読み込みしてください。")
        }
    }
}

pub fn unchanged_on_write_error(lang: Lang, err: impl std::fmt::Display) -> String {
    match lang {
        Lang::ZhHans => format!("没有更改现有快捷键。\n{err}"),
        Lang::En => format!("Existing shortcuts were left unchanged.\n{err}"),
        Lang::Ja => format!("既存のショートカットは変更されませんでした。\n{err}"),
    }
}

pub fn hotkeys_occupied(lang: Lang, state: &str, details: &str) -> String {
    match lang {
        Lang::ZhHans => {
            format!("以下快捷键被占用或不可用。{state}\n\n{details}\n\n请重新设置快捷键。")
        }
        Lang::En => format!(
            "The following shortcuts are in use or unavailable. {state}\n\n{details}\n\nChoose different shortcuts."
        ),
        Lang::Ja => format!(
            "次のショートカットは使用中または無効です。{state}\n\n{details}\n\n別のキーを設定してください。"
        ),
    }
}

pub fn skipped_missing_sources(lang: Lang, ids: &[&str]) -> String {
    match lang {
        Lang::ZhHans => format!("已跳过 {}，其余配置已加载。", ids.join("、")),
        Lang::En => format!("Skipped {}; remaining shortcuts loaded.", ids.join(", ")),
        Lang::Ja => format!(
            "{} をスキップし、残りの設定を読み込みました。",
            ids.join("、")
        ),
    }
}

pub fn active_hotkeys_count(lang: Lang, count: usize) -> String {
    match lang {
        Lang::ZhHans => format!("已启用 {count} 个快捷键。"),
        Lang::En => format!("{count} shortcut(s) active."),
        Lang::Ja => format!("{count} 件のショートカットを有効化しました。"),
    }
}

pub fn add_missing_failed(lang: Lang, err: impl std::fmt::Display) -> String {
    match lang {
        Lang::ZhHans => format!("无法添加新输入源。\n{err}"),
        Lang::En => format!("Could not append new input sources.\n{err}"),
        Lang::Ja => format!("新しい入力ソースを追加できませんでした。\n{err}"),
    }
}

#[cfg(any(windows, test))]
pub fn notepad_launch_failed(lang: Lang, path: &Path, err: impl std::fmt::Display) -> String {
    match lang {
        Lang::ZhHans => format!(
            "无法启动记事本，请手动编辑以下文件。\n{}\n{err}",
            path.display()
        ),
        Lang::En => format!(
            "Could not start Notepad. Edit this file manually:\n{}\n{err}",
            path.display()
        ),
        Lang::Ja => format!(
            "メモ帳を起動できません。次のファイルを手動で編集してください:\n{}\n{err}",
            path.display()
        ),
    }
}

pub fn unconfirmed_switch_body(lang: Lang, label: &str) -> String {
    match lang {
        Lang::ZhHans => format!("当前应用未切换到“{label}”。应用可能拒绝了请求。"),
        Lang::En => format!("The active app did not switch to \"{label}\"."),
        Lang::Ja => format!("現在のアプリが「{label}」に切り替わりませんでした。"),
    }
}

pub fn mutex_check_failed(lang: Lang, err: impl std::fmt::Display) -> String {
    match lang {
        Lang::ZhHans => format!("无法检查运行状态。\n{err}"),
        Lang::En => format!("Could not check running instance.\n{err}"),
        Lang::Ja => format!("実行状態を確認できませんでした。\n{err}"),
    }
}

pub fn fallback_source_name(lang: Lang, id: u32) -> String {
    match lang {
        Lang::ZhHans => format!("输入源 {id:08X}"),
        Lang::En => format!("Input Source {id:08X}"),
        Lang::Ja => format!("入力ソース {id:08X}"),
    }
}

pub fn post_switch_failed(lang: Lang, err: impl std::fmt::Display) -> String {
    match lang {
        Lang::ZhHans => format!("无法向当前窗口请求切换。请检查应用权限。\n{err}"),
        Lang::En => format!("Could not send switch request to the active window.\n{err}"),
        Lang::Ja => format!("現在のウィンドウに切替要求を送信できませんでした。\n{err}"),
    }
}

pub fn recorder_open_failed(lang: Lang, err: impl std::fmt::Display) -> String {
    match lang {
        Lang::ZhHans => format!("无法打开快捷键设置。\n{err}"),
        Lang::En => format!("Could not open shortcut recorder.\n{err}"),
        Lang::Ja => format!("ショートカット設定を開けませんでした。\n{err}"),
    }
}

pub fn recorder_current_label(lang: Lang, current: &str) -> String {
    match lang {
        Lang::ZhHans => format!("当前快捷键    {current}"),
        Lang::En => format!("Current shortcut    {current}"),
        Lang::Ja => format!("現在のショートカット    {current}"),
    }
}

pub fn settings_open_failed_body(lang: Lang, err: impl std::fmt::Display) -> String {
    match lang {
        Lang::ZhHans => format!("可通过托盘菜单中的“设置快捷键”继续使用。\n{err}"),
        Lang::En => format!("Use Record Shortcut in the tray menu instead.\n{err}"),
        Lang::Ja => {
            format!("トレイメニューの「ショートカット設定」から引き続き使用できます。\n{err}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_atomic_persistence_and_utf16_surrogate_safety() {
        assert_eq!(lang_from_win_langid(0x0804), Lang::ZhHans);
        assert_eq!(lang_from_win_langid(0x0404), Lang::ZhHans);
        assert_eq!(lang_from_win_langid(0x0411), Lang::Ja);
        assert_eq!(lang_from_win_langid(0x0409), Lang::En);
        assert_eq!(lang_from_win_langid(0x0407), Lang::En);

        let dir = std::env::temp_dir().join(format!("kotoha-pref-test-{}", std::process::id()));
        let path = dir.join("settings.txt");
        for lang_pref in LangPref::ALL {
            for theme_pref in ThemePref::ALL {
                let saved = AppSettings {
                    lang: lang_pref,
                    theme: theme_pref,
                };
                save_settings(&path, saved).unwrap();
                assert_eq!(load_settings(&path), saved);
            }
        }
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);

        assert_eq!(
            parse_settings("\u{feff}# comment\r\nlanguage = ja\r\ntheme = dark\r\n"),
            AppSettings {
                lang: LangPref::Ja,
                theme: ThemePref::Dark,
            }
        );
        assert_eq!(parse_settings("invalid"), AppSettings::default());

        // '😀' encodes to 2 UTF-16 code units (high surrogate 0xD83D + low 0xDE00).
        // Buffer N=3 has capacity for N-1 = 2 units -> fits cleanly + NUL.
        let fits: [u16; 3] = encode_utf16_fixed("😀");
        assert_eq!(fits, [0xD83D, 0xDE00, 0]);
        // Buffer N=3 with "a😀" (3 code units) truncates at 2 units ("a" + high surrogate);
        // trailing high surrogate MUST be stripped to 0 so UTF-16 stays well-formed.
        let split: [u16; 3] = encode_utf16_fixed("a😀");
        assert_eq!(split, [b'a' as u16, 0, 0]);
        assert!(String::from_utf16(&split[..1]).is_ok());
    }
}
