import AppKit
import Foundation

enum AppLanguage: String, CaseIterable {
    case zhHans = "zh-Hans"
    case en = "en"
    case ja = "ja"

    static func detect(from preferred: [String] = Locale.preferredLanguages) -> AppLanguage {
        for tag in preferred {
            let lower = tag.lowercased()
            if lower.hasPrefix("zh") { return .zhHans }
            if lower.hasPrefix("ja") { return .ja }
            if lower.hasPrefix("en") { return .en }
        }
        return .en
    }
}

enum LanguagePreference: String, CaseIterable, Identifiable {
    case auto = "auto"
    case zhHans = "zh-Hans"
    case en = "en"
    case ja = "ja"

    var id: String { rawValue }

    var resolved: AppLanguage {
        switch self {
        case .auto: return AppLanguage.detect()
        case .zhHans: return .zhHans
        case .en: return .en
        case .ja: return .ja
        }
    }

    func title(in lang: AppLanguage) -> String {
        switch self {
        case .auto:
            switch lang {
            case .zhHans: return "跟随系统"
            case .en: return "Auto"
            case .ja: return "自動"
            }
        case .zhHans: return "简体中文"
        case .en: return "English"
        case .ja: return "日本語"
        }
    }
}

enum ThemePreference: String, CaseIterable, Identifiable {
    case auto = "auto"
    case light = "light"
    case dark = "dark"

    var id: String { rawValue }

    var nsAppearance: NSAppearance? {
        switch self {
        case .auto: return nil
        case .light: return NSAppearance(named: .aqua)
        case .dark: return NSAppearance(named: .darkAqua)
        }
    }

    func title(in lang: AppLanguage) -> String {
        switch self {
        case .auto:
            switch lang {
            case .zhHans: return "跟随系统"
            case .en: return "Auto"
            case .ja: return "自動"
            }
        case .light:
            switch lang {
            case .zhHans: return "浅色"
            case .en: return "Light"
            case .ja: return "ライト"
            }
        case .dark:
            switch lang {
            case .zhHans: return "深色"
            case .en: return "Dark"
            case .ja: return "ダーク"
            }
        }
    }
}

struct L10n {
    let lang: AppLanguage

    init(_ lang: AppLanguage = AppLanguage.detect()) {
        self.lang = lang
    }

    private func pick(_ zh: String, _ en: String, _ ja: String) -> String {
        switch lang {
        case .zhHans: return zh
        case .en: return en
        case .ja: return ja
        }
    }

    var settingsWindowTitle: String { pick("Kotoha 设置", "Kotoha Settings", "Kotoha 設定") }
    var aboutMenu: String { pick("关于 Kotoha", "About Kotoha", "Kotoha について") }
    var aboutSummary: String {
        pick(
            "跨平台全局输入法快捷键切换工具",
            "Global Input Source Shortcut Switcher",
            "グローバル入力ソース切替ツール"
        )
    }
    var refreshMenu: String { pick("刷新输入法", "Refresh Input Sources", "入力ソースを更新") }
    var hideMenu: String { pick("隐藏 Kotoha", "Hide Kotoha", "Kotoha を非表示") }
    var hideOthersMenu: String { pick("隐藏其他", "Hide Others", "ほかを非表示") }
    var showAllMenu: String { pick("全部显示", "Show All", "すべてを表示") }
    var quitMenu: String { pick("退出 Kotoha", "Quit Kotoha", "Kotoha を終了") }
    var windowMenu: String { pick("窗口", "Window", "ウインドウ") }
    var minimizeMenu: String { pick("最小化", "Minimize", "しまう") }
    var closeWindowMenu: String { pick("关闭窗口", "Close Window", "ウインドウを閉じる") }

    var reRegisterShortcuts: String { pick("重新注册快捷键", "Re-register Shortcuts", "ショートカットを再登録") }
    var settingsEllipsis: String { pick("设置…", "Settings…", "設定…") }
    var nativeSettingsEllipsis: String { pick("使用原生设置…", "Native Settings…", "ネイティブ設定を開く…") }

    var inputSourcesSection: String { pick("输入法", "Input Sources", "入力ソース") }
    var shortcutColumn: String { pick("快捷键", "Shortcut", "ショートカット") }
    var recordingHeaderHint: String {
        pick("Esc 取消 · ⌫ 清除", "Esc Cancel · ⌫ Clear", "Esc キャンセル · ⌫ 消去")
    }
    var refreshTooltip: String {
        pick(
            "刷新输入法并重新注册快捷键",
            "Refresh input sources and re-register shortcuts",
            "入力ソースを更新してショートカットを再登録"
        )
    }
    var noInputSources: String {
        pick(
            "未找到输入法，请在系统设置中添加后刷新。",
            "No input sources found. Add one in System Settings and refresh.",
            "入力ソースが見つかりません。システム設定で追加してから更新してください。"
        )
    }
    var generalSection: String { pick("通用", "General", "一般") }
    var languageLabel: String { pick("界面语言", "Language", "表示言語") }
    var themeLabel: String { pick("外观主题", "Appearance", "外観") }
    var showMenuBarIcon: String { pick("在菜单栏显示图标", "Show icon in menu bar", "メニューバーにアイコンを表示") }
    var showMenuBarBadge: String {
        pick(
            "菜单栏显示当前输入法标识",
            "Show active input badge in menu bar",
            "メニューバーに現在の入力ソースを表示"
        )
    }
    var showSwitchHint: String {
        pick("切换后短暂显示提示", "Show switch indicator", "切替時に入力ソース名を表示")
    }
    var loginApprovalNeeded: String {
        pick("登录启动需要系统批准", "Login item requires approval", "ログイン項目の許可が必要です")
    }
    var openLoginItems: String { pick("打开登录项…", "Open Login Items…", "ログイン項目を開く…") }
    var launchAtLogin: String { pick("登录时启动", "Open at login", "ログイン時に開く") }

    var pressShortcut: String { pick("按下组合键", "Type Shortcut", "キーを入力") }
    var recordShortcut: String { pick("录制快捷键", "Record", "ショートカット") }
    var recordTooltip: String {
        pick(
            "点击录制，按 Esc 取消，按退格键清除",
            "Click to record, Esc to cancel, Delete to clear",
            "クリックで記録、Esc でキャンセル、削除キーで消去"
        )
    }
    var cancel: String { pick("取消", "Cancel", "キャンセル") }
    var clearShortcut: String { pick("清除快捷键", "Clear shortcut", "ショートカットを消去") }
    var activeInputSource: String { pick("当前输入法", "Active", "使用中") }
    var retry: String { pick("重试", "Retry", "再試行") }
    var spaceKey: String { pick("空格", "Space", "スペース") }

    var waitingForKawaIssue: String { pick("等待 Kawa", "Waiting for Kawa", "Kawa 終了待ち") }
    var registrationFailedIssue: String { pick("注册失败", "Failed", "登録失敗") }
    var autoEnableAfterKawa: String {
        pick(
            "退出 Kawa 后自动启用",
            "Enabled automatically after quitting Kawa",
            "Kawa 終了後に自動で有効になります"
        )
    }
    var partialFailuresNotice: String {
        pick(
            "部分快捷键不可用，请检查其他应用的快捷键冲突。",
            "Some shortcuts could not be registered. Check for conflicts in other apps.",
            "一部のショートカットを登録できません。他アプリとの競合を確認してください。"
        )
    }
    var reopenToAccessSettingsNotice: String {
        pick(
            "隐藏菜单栏图标后，再次打开 Kotoha 即可回到设置。",
            "Reopen Kotoha from Finder or Spotlight to return to Settings.",
            "メニューバー非表示時は、Kotoha を再度開くと設定に戻れます。"
        )
    }
    var recordingPausedNotice: String {
        pick(
            "请按下新的组合键，录制期间全局快捷键暂停。",
            "Press a key combination. Global shortcuts are paused while recording.",
            "新しいキーの組み合わせを押してください（記録中は一時停止します）。"
        )
    }
    var modifierRequirement: String {
        pick(
            "请加上 ⌘、⌥ 或 ⌃，也可单独使用 F1–F20。",
            "Include ⌘, ⌥, or ⌃, or use F1–F20 alone.",
            "⌘、⌥、⌃ を含めるか、F1–F20 を単独で使用してください。"
        )
    }
    var switchBlockedHint: String {
        pick(
            "未切换，请检查当前应用的输入限制",
            "Input source unchanged — check the active app's input restrictions",
            "切り替わりませんでした。現在のアプリの入力制限を確認してください"
        )
    }
    var pipeOpenError: String {
        pick(
            "无法打开设置通信管道。",
            "Could not open settings communication pipe.",
            "設定通信パイプを開けませんでした。"
        )
    }
    var sourceNotFound: String {
        pick(
            "找不到此输入法，请刷新后重试。",
            "Input source not found. Refresh and try again.",
            "入力ソースが見つかりません。更新して再試行してください。"
        )
    }
    var invalidRecordedShortcut: String {
        pick(
            "此快捷键不可用，请重新录制。",
            "This shortcut is unavailable. Record another combination.",
            "このショートカットは使用できません。もう一度記録してください。"
        )
    }
    var invalidConfigChars: String {
        pick("配置中包含无效字符。", "Configuration contains invalid characters.", "設定に無効な文字が含まれています。")
    }
    var unsupportedMacKey: String {
        pick("这个按键在 Mac 上不可用。", "This key is not available on Mac.", "このキーは Mac では使用できません。")
    }
    var invalidShortcut: String {
        pick("快捷键无效。", "Invalid shortcut.", "ショートカットが無効です。")
    }
    var invalidSourceID: String {
        pick("输入法标识无效。", "Invalid input source identifier.", "入力ソース ID が無効です。")
    }
    var sourceDisabledError: String {
        pick(
            "该输入法已停用，请在系统设置中重新启用。",
            "This input source is disabled. Re-enable it in System Settings.",
            "この入力ソースは無効です。システム設定で再度有効にしてください。"
        )
    }

    func switchTo(_ name: String) -> String {
        pick("切换到\(name)", "Switch to \(name)", "\(name) に切り替え")
    }

    func setShortcutFor(_ name: String) -> String {
        pick("设置\(name)的快捷键", "Set shortcut for \(name)", "\(name) のショートカットを設定")
    }

    func clearShortcutFor(_ name: String) -> String {
        pick("清除\(name)的快捷键", "Clear shortcut for \(name)", "\(name) のショートカットを消去")
    }

    func registrationFailedCode(_ code: Int32) -> String {
        pick("注册失败（\(code)）", "Registration failed (\(code))", "登録失敗（\(code)）")
    }

    func kawaRunningNotice(_ count: Int) -> String {
        pick(
            "Kawa 仍在运行。退出 Kawa 后将自动启用 \(count) 组快捷键。",
            "Kawa is still running. \(count) shortcut(s) will activate once Kawa quits.",
            "Kawa が実行中です。終了すると \(count) 件のショートカットが有効になります。"
        )
    }

    func importedFromKawaNotice(_ count: Int) -> String {
        pick(
            "已从 Kawa 导入 \(count) 组快捷键。",
            "Imported \(count) shortcut(s) from Kawa.",
            "Kawa から \(count) 件のショートカットを読み込みました。"
        )
    }

    func recoveredBindings(_ count: Int, key: String, detail: String) -> String {
        pick(
            "已恢复 \(count) 组快捷键，原配置已备份到 \(key)。\(detail)",
            "Recovered \(count) shortcut(s). Original saved under \(key). \(detail)",
            "ショートカットを \(count) 件復元しました。元の設定は \(key) に保存しました。\(detail)"
        )
    }

    var bindingsReadOnly: String {
        pick(
            "无法确认原配置和备份，已暂停保存快捷键。请检查偏好设置后重新启动。",
            "Could not verify the original shortcuts and backup. Saving is disabled. Check preferences and restart.",
            "元の設定とバックアップを確認できないため保存を停止しました。設定を確認して再起動してください。"
        )
    }

    func loginItemError(_ detail: String) -> String {
        pick(
            "登录项设置失败。请将 Kotoha 放入“应用程序”后重试。\(detail)",
            "Failed to update login item. Move Kotoha to Applications and try again. \(detail)",
            "ログイン項目を設定できませんでした。Kotoha を「アプリケーション」に移動して再試行してください。\(detail)"
        )
    }

    func alreadyAssigned(_ key: String, to source: String) -> String {
        pick(
            "\(key) 已分配给“\(source)”。请先清除原快捷键。",
            "\(key) is already assigned to \"\(source)\". Clear it first.",
            "\(key) は「\(source)」に割り当てられています。先に解除してください。"
        )
    }

    func registerShortcutFailed(_ key: String, code: Int32) -> String {
        pick(
            "\(key) 注册失败（\(code)），原设置已保留。请检查其他应用的快捷键。",
            "Failed to register \(key) (\(code)); previous shortcut kept. Check other apps.",
            "\(key) を登録できませんでした（\(code)）。元の設定を保持しました。"
        )
    }

    func sourceSwitchFailed(_ status: Int32) -> String {
        pick(
            "macOS 无法切换到该输入法（错误 \(status)）。",
            "macOS could not switch to this input source (error \(status)).",
            "macOS がこの入力ソースに切り替えられませんでした（エラー \(status)）。"
        )
    }
}
