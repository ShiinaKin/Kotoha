import AppKit

struct Shortcut: Hashable {
    let keyCode: UInt32
    let modifiers: UInt32
    static let allowed: NSEvent.ModifierFlags = [.command, .option, .control, .shift]
    private static let masks: [(NSEvent.ModifierFlags, UInt32, String)] = [
        (.control, 2, "⌃"), (.option, 1, "⌥"), (.shift, 4, "⇧"), (.command, 8, "⌘")
    ]

    // Physical macOS positions -> shared virtual keys. Letter positions are
    // independent of the active IME. Keep non-equivalent keys (JIS, keypad ↩)
    // in the extension range rather than merging them with other shortcuts.
    private static let virtualKeys: [UInt32: UInt32] = {
        var keys: [UInt32: UInt32] = [
             0:65,  1:83,  2:68,  3:70,  4:72,  5:71,  6:90,  7:88,  8:67,  9:86,
            10:0xe2, 11:66, 12:81, 13:87, 14:69, 15:82, 16:89, 17:84,
            18:49, 19:50, 20:51, 21:52, 22:54, 23:53, 24:0xbb, 25:57, 26:55,
            27:0xbd, 28:56, 29:48, 30:0xdd, 31:79, 32:85, 33:0xdb, 34:73, 35:80,
            36:13, 37:76, 38:74, 39:0xde, 40:75, 41:0xba, 42:0xdc, 43:0xbc,
            44:0xbf, 45:78, 46:77, 47:0xbe, 48:9, 49:32, 50:0xc0, 51:8, 53:27,
            65:0x6e, 67:0x6a, 69:0x6b, 71:0x0c, 75:0x6f, 78:0x6d,
            95:0x6c, 114:0x2f, 115:0x24, 116:0x21, 117:0x2e, 119:0x23,
            121:0x22, 123:0x25, 124:0x27, 125:0x28, 126:0x26
        ]
        for (i, code) in [82,83,84,85,86,87,88,89,91,92].enumerated() {
            keys[UInt32(code)] = 0x60 + UInt32(i)
        }
        for (i, code) in [122,120,99,118,96,97,98,100,101,109,103,111,105,107,113,106,64,79,80,90].enumerated() {
            keys[UInt32(code)] = 0x70 + UInt32(i)
        }
        return keys
    }()
    private static let macCodes = Dictionary(uniqueKeysWithValues: virtualKeys.map { ($1, $0) })

    init(keyCode: UInt32, modifiers: UInt32) {
        self.keyCode = keyCode
        self.modifiers = modifiers & UInt32(Self.allowed.rawValue)
    }

    init?(vk: UInt32, mask: UInt32) {
        let mac: UInt32
        if let known = Self.macCodes[vk] {
            mac = known
        } else if (0x100...0x17f).contains(vk), Self.virtualKeys[vk - 0x100] == nil {
            mac = vk - 0x100
        } else { return nil }
        let flags = Self.masks.reduce(UInt32(0)) { $0 | (mask & $1.1 == 0 ? 0 : UInt32($1.0.rawValue)) }
        self.init(keyCode: mac, modifiers: flags)
        guard canonical != nil else { return nil }
    }

    var canonical: String? {
        guard keyCode < 128, !(54...63).contains(keyCode) else { return nil }
        let key = Self.virtualKeys[keyCode] ?? (0x100 + keyCode)
        let mask = Self.masks.reduce(UInt32(0)) { $0 | (modifiers & UInt32($1.0.rawValue) == 0 ? 0 : $1.1) }
        var text = [CChar](repeating: 0, count: 64)
        guard kh_format(key, mask, &text, text.count) == 0 else { return nil }
        return String(cString: text)
    }

    var label: String {
        label(in: .zhHans)
    }

    func label(in lang: AppLanguage) -> String {
        let flags = Self.masks.filter { modifiers & UInt32($0.0.rawValue) != 0 }.map { $0.2 }.joined()
        let symbols: [UInt32: String] = [
            10:"§", 24:"=", 27:"-", 30:"]", 33:"[", 36:"↩", 39:"'", 41:";", 42:"\\",
            43:",", 44:"/", 47:".", 48:"⇥", 49:L10n(lang).spaceKey, 50:"`", 51:"⌫", 53:"⎋", 76:"⌤", 81:"Num=",
            93:"¥", 94:"_", 102:"英数", 104:"かな", 115:"↖", 116:"⇞", 117:"⌦",
            119:"↘", 121:"⇟", 123:"←", 124:"→", 125:"↓", 126:"↑"
        ]
        return flags + (symbols[keyCode] ?? canonical?.components(separatedBy: "+").last ?? "?")
    }
}

struct SettingsError: LocalizedError {
    let message: String
    init(_ message: String) { self.message = message }
    var errorDescription: String? { message }
}

enum BindingCodec {
    private final class ResultBox {
        var shortcuts = [String: Shortcut]()
        var unsupported = false
    }

    static func decode(_ text: String, lang: AppLanguage = .zhHans) throws -> [String: Shortcut] {
        let tr = L10n(lang)
        guard !text.utf8.contains(0) else { throw SettingsError(tr.invalidConfigChars) }
        let box = ResultBox()
        var reason = [CChar](repeating: 0, count: 512)
        let status = kh_parse_in(text, lang.rawValue, Unmanaged.passUnretained(box).toOpaque(), { context, id, vk, mask in
            guard let context, let id else { return }
            let box = Unmanaged<ResultBox>.fromOpaque(context).takeUnretainedValue()
            if let shortcut = Shortcut(vk: vk, mask: mask) {
                box.shortcuts[String(cString: id)] = shortcut
            } else {
                box.unsupported = true
            }
        }, &reason, reason.count)
        guard status == 0 else { throw SettingsError(String(cString: reason)) }
        guard !box.unsupported else { throw SettingsError(tr.unsupportedMacKey) }
        return box.shortcuts
    }

    // Only used after strict decoding fails. Keep the first valid binding
    // for each source and key, including sources currently disabled in macOS.
    static func recover(_ text: String, lang: AppLanguage) -> [String: Shortcut] {
        guard text.utf8.count <= 65_536 else { return [:] }
        var result = [String: Shortcut]()
        var used = Set<Shortcut>()
        for line in text.split(whereSeparator: { $0 == "\n" || $0 == "\r\n" }) {
            guard let entry = try? decode(String(line), lang: lang).first,
                  result[entry.key] == nil, used.insert(entry.value).inserted else { continue }
            result[entry.key] = entry.value
        }
        return result
    }

    static func encode(_ bindings: [String: Shortcut], lang: AppLanguage = .zhHans) throws -> String {
        let tr = L10n(lang)
        let text = try bindings.keys.sorted().map { id -> String in
            guard let key = bindings[id]?.canonical else { throw SettingsError(tr.invalidShortcut) }
            return "\(id) = \(key)"
        }.joined(separator: "\n")
        guard try decode(text, lang: lang) == bindings else { throw SettingsError(tr.invalidSourceID) }
        return text
    }
}

// Keep the original intact until the first explicit edit. A failed backup
// or an unsupported preferences type must never turn into an empty save.
struct BindingRecovery {
    let original: String?
    let backupKey: String?

    init(original: String?, defaults: UserDefaults, preview: Bool) {
        self.original = original
        guard let original, !preview else { backupKey = nil; return }
        var key = "bindingsRecoveryBackup"
        var suffix = 1
        while let previous = defaults.object(forKey: key) {
            if previous as? String == original { backupKey = key; return }
            suffix += 1
            key = "bindingsRecoveryBackup.\(suffix)"
        }
        defaults.set(original, forKey: key)
        backupKey = defaults.object(forKey: key) as? String == original ? key : nil
    }

    func canSave(in defaults: UserDefaults) -> Bool {
        guard let original, let backupKey else { return false }
        return defaults.object(forKey: "bindings") as? String == original
            && defaults.object(forKey: backupKey) as? String == original
    }
}
