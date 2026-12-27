import Carbon
import Foundation

struct InputSource: Equatable {
    let id: String
    let name: String
    let languages: [String]

    var badge: String {
        let language = languages.first ?? ""
        switch language.split(separator: "-").first {
        case "en": return "A"
        case "zh": return language.contains("Hant") ? "繁" : (id.hasSuffix(".ITABC") ? "拼" : "中")
        case "ja": return "あ"
        case "ko": return "한"
        default: return String((language.isEmpty ? name : language).prefix(2)).uppercased()
        }
    }

    func language(in lang: AppLanguage) -> String {
        guard let first = languages.first else { return "" }
        return Locale(identifier: lang.rawValue).localizedString(forIdentifier: first) ?? first
    }
}

/// Text Input Source Services must run on the main thread in a GUI app.
enum InputSources {
    private enum SelectionError: LocalizedError {
        case unavailable(AppLanguage)
        case failed(OSStatus, AppLanguage)

        var errorDescription: String? {
            switch self {
            case let .unavailable(lang):
                return L10n(lang).sourceDisabledError
            case let .failed(status, lang):
                return L10n(lang).sourceSwitchFailed(status)
            }
        }
    }

    // Only enabled, selectable keyboard sources. This excludes palettes and
    // parent input methods whose individual modes have their own source IDs.
    private static func keyboards() -> [TISInputSource] {
        let filter: [String: Any] = [
            kTISPropertyInputSourceCategory as String: kTISCategoryKeyboardInputSource as String,
            kTISPropertyInputSourceIsSelectCapable as String: true
        ]
        guard let array = TISCreateInputSourceList(filter as CFDictionary, false)?.takeRetainedValue()
        else { return [] }
        return array as? [TISInputSource] ?? []
    }

    private static func property(_ source: TISInputSource, _ key: CFString) -> AnyObject? {
        guard let value = TISGetInputSourceProperty(source, key) else { return nil }
        return Unmanaged<AnyObject>.fromOpaque(value).takeUnretainedValue()
    }

    private static func identifier(_ source: TISInputSource) -> String? {
        property(source, kTISPropertyInputSourceID) as? String
    }

    static func enabled() -> [InputSource] {
        var seen = Set<String>()
        return keyboards().compactMap { source in
            guard let id = identifier(source), seen.insert(id).inserted else { return nil }
            let name = property(source, kTISPropertyLocalizedName) as? String ?? id
            let languages = property(source, kTISPropertyInputSourceLanguages) as? [String] ?? []
            return InputSource(id: id, name: name, languages: languages)
        }
    }

    static func currentID() -> String? {
        guard let source = TISCopyCurrentKeyboardInputSource()?.takeRetainedValue() else { return nil }
        return identifier(source)
    }

    static func select(_ id: String, lang: AppLanguage = .zhHans) throws {
        // Resolve on demand so we never reuse a disabled or removed input source.
        guard let source = keyboards().first(where: { identifier($0) == id }) else {
            throw SelectionError.unavailable(lang)
        }
        let result = TISSelectInputSource(source)
        guard result == noErr else { throw SelectionError.failed(result, lang) }
    }

    /// Remove the returned observers from DistributedNotificationCenter.default().
    static func observeChanges(_ handler: @escaping () -> Void) -> [NSObjectProtocol] {
        let names = [
            kTISNotifySelectedKeyboardInputSourceChanged as String,
            kTISNotifyEnabledKeyboardInputSourcesChanged as String
        ]
        return names.map { name in
            DistributedNotificationCenter.default().addObserver(
                forName: Notification.Name(name), object: nil, queue: .main
            ) { _ in handler() }
        }
    }
}
