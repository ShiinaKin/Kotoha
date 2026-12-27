import AppKit
import SwiftUI

private func require(_ passes: @autoclosure () throws -> Bool, _ reason: String) throws {
    guard try passes() else { throw SettingsError(reason) }
}

@main
enum TestMain {
    static func main() {
        do {
            try testCodec()
            try testRecovery()
            try testLegacy()
            if CommandLine.arguments.contains("--inspect") || CommandLine.arguments.contains("--live") {
                try inspect()
            }
            if CommandLine.arguments.contains("--live") { try live() }
            if CommandLine.arguments.contains("--preview") { try preview() }
            print("OK")
        } catch {
            fputs("Failed: \(error.localizedDescription)\n", stderr)
            exit(1)
        }
    }

    static func testCodec() throws {
        let sample = try BindingCodec.decode("apple.ABC = Shift+Cmd+E\napple.CN=Option+Ctrl+J\nother = F19\n")
        try require(sample["apple.ABC"]?.label == "⇧⌘E", "macOS label")
        try require(sample["apple.CN"]?.label == "⌃⌥J", "modifier order")
        try require(sample["other"]?.label == "F19", "function keys")
        let space = Shortcut(keyCode: 49, modifiers: 0x100000)
        try require(space.label(in: .zhHans) == "⌘空格", "zh space label")
        try require(space.label(in: .en) == "⌘Space", "en space label")
        try require(space.label(in: .ja) == "⌘スペース", "ja space label")
        try require(AppLanguage.detect(from: ["ja-JP", "en-US"]) == .ja, "detect ja")
        try require(AppLanguage.detect(from: ["zh-Hant-HK"]) == .zhHans, "detect zh")
        try require(AppLanguage.detect(from: ["fr-FR"]) == .en, "fallback en")
        do {
            _ = try BindingCodec.decode("a = Shift+Q", lang: .en)
            throw SettingsError("expected en error")
        } catch {
            try require(error.localizedDescription.contains("Line 1:"), "en ffi diagnostic")
        }
        do {
            _ = try BindingCodec.decode("a = Shift+Q", lang: .ja)
            throw SettingsError("expected ja error")
        } catch {
            try require(error.localizedDescription.contains("1 行目:"), "ja ffi diagnostic")
        }
        let twoKeys = ["x": Shortcut(keyCode: 14, modifiers: 0x120000), "y": Shortcut(keyCode: 8, modifiers: 0x120000)]
        try require(try BindingCodec.decode(BindingCodec.encode(twoKeys)) == twoKeys, "bindings round trip")
        try require(try BindingCodec.encode([:]).isEmpty, "reset")
        for bad in ["x=Cmd+C\ny=Win+C", "x=Shift+Q", "x=Win+Mac14", "a=F8\0b=F9", "x=Ctrl+Insert"] {
            try require((try? BindingCodec.decode(bad)) == nil, "accepted invalid config")
        }
        for code in UInt32(0)...127 {
            for mask in [0,0x100000,0x1e0000] as [UInt32] {
                let value = Shortcut(keyCode: code, modifiers: mask)
                if let label = value.canonical {
                    try require(try BindingCodec.decode("k=\(label)")["k"] == value, "code \(code) maps to \(label)")
                }
            }
        }
        print("PASS Swift ↔ Rust round trips, collisions, malformed data")
    }

    static func testRecovery() throws {
        final class Memory: UserDefaults {
            var values = [String: Any]()
            var writable = true
            override func set(_ value: Any?, forKey key: String) {
                if writable { values[key] = value }
            }
            override func object(forKey key: String) -> Any? { values[key] }
        }
        let prefs = Memory()
        let damaged = "a=F7\r\nb=bad\r\nc=F9\na=F10\nd=F9\ne=F8\0"
        prefs.set(damaged, forKey: "bindings")
        var valid = BindingCodec.recover(damaged, lang: .en)
        try require(valid == BindingCodec.decode("a=F7\nc=F9"), "first valid bindings survive")
        let preview = BindingRecovery(original: damaged, defaults: prefs, preview: true)
        try require(preview.backupKey == nil && prefs.values.count == 1, "preview writes nothing")
        prefs.writable = false
        let failed = BindingRecovery(original: damaged, defaults: prefs, preview: false)
        try require(!failed.canSave(in: prefs), "failed backup blocks writes")
        prefs.writable = true
        prefs.set("older", forKey: "bindingsRecoveryBackup")
        let recovery = BindingRecovery(original: damaged, defaults: prefs, preview: false)
        try require(recovery.canSave(in: prefs), "backup succeeds")
        try require(prefs.values["bindingsRecoveryBackup"] as? String == "older", "preserve previous backup")
        valid["b"] = try BindingCodec.decode("b=F8")["b"]
        prefs.set(try BindingCodec.encode(valid), forKey: "bindings")
        try require(prefs.values["bindingsRecoveryBackup.2"] as? String == damaged, "original preserved")
        try require(!recovery.canSave(in: prefs), "reject changed original")
        try require(try BindingCodec.decode(prefs.values["bindings"] as? String ?? "") == valid, "edit after recovery")
        print("PASS partial recovery, backup protection and subsequent edit")
    }

    static func testLegacy() throws {
        let fields: [String: Any] = [
            "$archiver": "NSKeyedArchiver",
            "$objects": ["$null", ["KeyCode": 14, "ModifierFlags": 1179648], ["$classname": "MASShortcut"]] as [Any]
        ]
        let data = try PropertyListSerialization.data(fromPropertyList: fields, format: .binary, options: 0)
        let source = InputSource(id: "apple.test", name: "ABC", languages: ["en"])
        let duplicate = InputSource(id: "apple.second", name: "Duplicate", languages: [])
        let prefs: [String: Any] = ["apple-test": data, "apple-second": data]
        let bindings = Legacy.bindings(for: [source, duplicate], from: prefs)
        try require(bindings.count == 1 && bindings[source.id]?.label == "⇧⌘E", "legacy plist")
        try require(Legacy.shortcut(in: Data([0,1,2])) == nil, "legacy malformed data")
        print("PASS legacy archive, duplicate handling and bad data")
    }

    static func inspect() throws {
        let sources = InputSources.enabled()
        let bindings = Legacy.bindings(for: sources, from: Legacy.preferences)
        let reading = try BindingCodec.decode(BindingCodec.encode(bindings))
        try require(reading == bindings && !sources.isEmpty, "inspect sources")
        for source in sources {
            print("\(source.id) \(source.name) \(bindings[source.id]?.label ?? "—")")
        }
        print("current", InputSources.currentID() ?? "—")
    }

    static func live() throws {
        // Opt-in manual integration test. Never send keystrokes to other apps.
        // Leave user bindings untouched and restore the active source on exit.
        let app = NSApplication.shared
        app.setActivationPolicy(.accessory)
        app.finishLaunching()
        let oldRunning = !NSRunningApplication.runningApplications(withBundleIdentifier: Legacy.bundleID).isEmpty
        print("Kawa running:", oldRunning)
        let registry = HotKeyRegistry()
        defer { registry.removeAll() }
        let rare = Shortcut(keyCode: 64, modifiers: 0x1e0000)
        for _ in 1...2 {
            let errors = registry.replace(with: ["test": rare])
            try require(errors.isEmpty, "register test hotkey \(errors)")
            registry.removeAll()
        }
        print("PASS register and release ⌃⌥⇧⌘F17 twice")
        let sources = InputSources.enabled()
        guard let before = InputSources.currentID(), sources.contains(where: { $0.id == before }) else {
            throw SettingsError("No restorable input source")
        }
        var restored = false
        defer { if !restored { try? InputSources.select(before) } }
        var observed = 0
        let tokens = InputSources.observeChanges { observed += 1 }
        defer { tokens.forEach { DistributedNotificationCenter.default().removeObserver($0) } }
        for id in sources.map(\.id).filter({ $0 != before }) + [before] {
            try InputSources.select(id)
            let timeout = Date(timeIntervalSinceNow: 0.75)
            repeat { RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.05)) }
            while InputSources.currentID() != id && Date() < timeout
            try require(InputSources.currentID() == id, "switch to \(id)")
            print("PASS switched", id)
        }
        restored = true
        print("Restored", before, "notifications:", observed)
    }

    static func preview() throws {
        let app = NSApplication.shared
        app.setActivationPolicy(.accessory)
        app.finishLaunching()
        app.applicationIconImage = NSImage(contentsOfFile: "macos/Resources/Kotoha.icns")
        let model = SettingsModel(preview: true)
        let window = makeSettingsWindow(model: model)
        guard let view = window.contentView else { throw SettingsError("settings content view") }
        if CommandLine.arguments.contains("--light") { window.appearance = NSAppearance(named: .aqua) }
        RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.15))
        window.displayIfNeeded()
        view.layoutSubtreeIfNeeded()
        let rect = view.bounds
        try require(rect.width > 450 && rect.height > 300 && rect.height < 1000, "invalid settings frame")
        guard let rep = view.bitmapImageRepForCachingDisplay(in: rect) else { throw SettingsError("preview") }
        view.cacheDisplay(in: rect, to: rep)
        try rep.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: "build/preview.png"))
        print("Window layout", rect)
        if let id = model.sources.first?.id {
            model.beginRecording(id)
            try require(model.recording == id, "begin recording")
            if let duplicate = model.bindings.first(where: { $0.key != id })?.value {
                model.setShortcut(duplicate, for: id)
                try require(model.message != nil && model.recording == id, "duplicate shortcut rejected")
            }
            model.setShortcut(Shortcut(keyCode: 64, modifiers: 0x1e0000), for: id)
            try require(model.recording == nil && model.bindings[id]?.label == "⌃⌥⇧⌘F17", "save shortcut")
            model.setShortcut(nil, for: id)
            try require(model.bindings[id] == nil, "clear shortcut")
            model.beginRecording(id)
            if let escape = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [],
                timestamp: 0, windowNumber: 0, context: nil, characters: "\u{1b}",
                charactersIgnoringModifiers: "\u{1b}", isARepeat: false, keyCode: 53) {
                model.capture(escape)
                try require(model.recording == nil && model.bindings[id] == nil, "escape to cancel")
            }
            for pref in [LanguagePreference.en, .ja, .zhHans, .auto] {
                model.languagePref = pref
            }
            for theme in [ThemePreference.light, .dark, .auto] {
                model.themePref = theme
            }
            model.showBadge = true
            try require(model.showBadge && model.languagePref == .auto && model.themePref == .auto, "badge, language and theme pref")
        }
        model.shutdown()
    }
}
