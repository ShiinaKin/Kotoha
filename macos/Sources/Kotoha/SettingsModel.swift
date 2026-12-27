import AppKit
import ServiceManagement
import SwiftUI

final class SettingsModel: ObservableObject {
    @Published private(set) var sources: [InputSource] = []
    @Published private(set) var current: String?
    @Published private(set) var bindings = [String: Shortcut]()
    @Published private(set) var failures = [String: Int32]()
    @Published private(set) var waitingForKawa = Set<String>()
    var hasInactiveKeys: Bool { !failures.isEmpty || !waitingForKawa.isEmpty }
    @Published private(set) var recording: String?
    @Published private(set) var loginStatus: SMAppService.Status = .notRegistered
    @Published var message: String?
    @Published var languagePref: LanguagePreference {
        didSet {
            guard oldValue != languagePref else { return }
            if !preview { defaults.set(languagePref.rawValue, forKey: "language") }
            message = nil
            onLanguageChange?()
            onStatusChange?()
        }
    }
    var lang: AppLanguage { languagePref.resolved }
    var tr: L10n { L10n(lang) }
    @Published var themePref: ThemePreference {
        didSet {
            guard oldValue != themePref else { return }
            if !preview { defaults.set(themePref.rawValue, forKey: "theme") }
            onThemeChange?()
            onStatusChange?()
        }
    }

    @Published var showIcon: Bool {
        didSet {
            guard oldValue != showIcon else { return }
            if !preview { defaults.set(showIcon, forKey: "showIcon") }
            onIconChange?()
            onStatusChange?()
        }
    }
    @Published var showBadge: Bool {
        didSet {
            guard oldValue != showBadge else { return }
            if !preview { defaults.set(showBadge, forKey: "showBadge") }
            onStatusChange?()
        }
    }
    @Published var showHint: Bool {
        didSet {
            guard oldValue != showHint else { return }
            if !preview { defaults.set(showHint, forKey: "showHint") }
            onStatusChange?()
        }
    }

    var onIconChange: (() -> Void)?
    var onLanguageChange: (() -> Void)?
    var onThemeChange: (() -> Void)?
    var onStatusChange: (() -> Void)?
    var onHint: ((String, Bool) -> Void)?
    @Published private(set) var imported = 0
    let firstRun: Bool
    private let defaults: UserDefaults
    private let preview: Bool
    private var recovery: BindingRecovery?
    private let registry = HotKeyRegistry()
    private var monitor: Any?
    private var observers = [NSObjectProtocol]()
    private var pendingSwitch: DispatchWorkItem?
    private var checkSerial = 0

    init(preview: Bool = false, defaults: UserDefaults = .standard) {
        self.preview = preview
        self.defaults = defaults
        let legacy = Legacy.preferences
        firstRun = defaults.object(forKey: "bindings") == nil
        let savedLang = defaults.string(forKey: "language").flatMap(LanguagePreference.init(rawValue:)) ?? .auto
        languagePref = savedLang
        themePref = defaults.string(forKey: "theme").flatMap(ThemePreference.init(rawValue:)) ?? .auto
        showIcon = defaults.object(forKey: "showIcon") as? Bool ?? (legacy["show-menubar-icon"] as? Bool ?? true)
        showBadge = defaults.object(forKey: "showBadge") as? Bool ?? false
        showHint = defaults.object(forKey: "showHint") as? Bool ?? (legacy["show-notification"] as? Bool ?? true)
        sources = InputSources.enabled()
        current = InputSources.currentID()
        let activeLang = savedLang.resolved
        if let raw = defaults.object(forKey: "bindings") {
            let saved = raw as? String
            let tr = L10n(activeLang)
            do {
                guard let saved else { throw SettingsError(tr.invalidConfigChars) }
                bindings = try BindingCodec.decode(saved, lang: activeLang)
            } catch {
                let protection = BindingRecovery(original: saved, defaults: defaults, preview: preview)
                recovery = protection
                if let saved { bindings = BindingCodec.recover(saved, lang: activeLang) }
                if let key = protection.backupKey {
                    message = tr.recoveredBindings(bindings.count, key: key, detail: error.localizedDescription)
                } else {
                    message = tr.bindingsReadOnly
                }
            }
        } else if !sources.isEmpty {
            do {
                let loaded = Legacy.bindings(for: sources, from: legacy)
                let value = try BindingCodec.encode(loaded, lang: activeLang)
                bindings = loaded
                imported = loaded.count
                if !preview {
                    defaults.set(value, forKey: "bindings")
                    defaults.set(showIcon, forKey: "showIcon")
                    defaults.set(showBadge, forKey: "showBadge")
                    defaults.set(showHint, forKey: "showHint")
                }
            } catch { message = error.localizedDescription }
        }
        guard !preview else { return }
        registry.onPress = { [weak self] id in self?.select(id) }
        observers = InputSources.observeChanges { [weak self] in self?.refresh() }
        refreshLogin()
        register()
    }

    func shutdown() {
        pendingSwitch?.cancel()
        observers.forEach { DistributedNotificationCenter.default().removeObserver($0) }
        observers.removeAll()
        endMonitor()
        registry.removeAll()
    }

    func refreshLogin() {
        if !preview { loginStatus = SMAppService.mainApp.status }
    }

    func setLogin(_ enabled: Bool) {
        guard !preview else { return }
        defer { refreshLogin() }
        do {
            if enabled { try SMAppService.mainApp.register() }
            else { try SMAppService.mainApp.unregister() }
            message = nil
        } catch {
            message = tr.loginItemError(error.localizedDescription)
        }
    }

    func refresh(retry: Bool = false) {
        let available = InputSources.enabled()
        let changed = available != sources
        if changed {
            sources = available
            if let recording, !available.contains(where: { $0.id == recording }) { endMonitor() }
        }
        let selected = InputSources.currentID()
        if selected != current { current = selected }
        if changed || retry { register() }
        onStatusChange?()
    }

    // Do not compete with a still-running copy of Kawa, even on systems
    // where Carbon permits the same chord in more than one application.
    private func apply(_ bindings: [String: Shortcut]) {
        let ids = Set(sources.map(\.id))
        var ready = bindings.filter { ids.contains($0.key) }
        var waiting = Set<String>()
        if !NSRunningApplication.runningApplications(withBundleIdentifier: Legacy.bundleID).isEmpty {
            let inUse = Set(Legacy.bindings(for: sources, from: Legacy.preferences).values)
            waiting = Set(ready.filter { inUse.contains($0.value) }.keys)
            ready = ready.filter { !waiting.contains($0.key) }
        }
        waitingForKawa = waiting
        failures = registry.replace(with: ready)
    }

    private func register() {
        guard !preview, recording == nil else { return }
        apply(bindings)
        onStatusChange?()
    }

    func beginRecording(_ id: String, external: Bool = false) {
        if id == recording {
            if !external { cancelRecording() }
            return
        }
        endMonitor()
        message = nil
        recording = id
        guard !preview else { return }
        registry.removeAll()
        // GPUI captures its own window's key events in the helper process.
        if external { return }
        // Local monitor exists only while the settings window is recording.
        // Release our own global registrations so a binding can be reassigned.
        monitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
            guard let self, self.recording != nil else { return event }
            if !event.isARepeat { self.capture(event) }
            return nil
        }
    }

    private func endMonitor() {
        if let monitor { NSEvent.removeMonitor(monitor) }
        monitor = nil
        recording = nil
    }

    func cancelRecording(keepingMessage: Bool = false) {
        guard recording != nil else { return }
        endMonitor()
        if !keepingMessage { message = nil }
        register()
    }

    func capture(_ event: NSEvent) {
        guard let id = recording else { return }
        let flags = event.modifierFlags.intersection(Shortcut.allowed)
        if flags.isEmpty {
            if event.keyCode == 53 { cancelRecording(); return }
            if [51, 117].contains(event.keyCode) { setShortcut(nil, for: id); return }
        }
        let shortcut = Shortcut(keyCode: UInt32(event.keyCode), modifiers: UInt32(flags.rawValue))
        guard shortcut.canonical != nil else {
            message = tr.modifierRequirement
            return
        }
        setShortcut(shortcut, for: id)
    }

    func setShortcut(_ key: Shortcut?, for id: String) {
        let currentLang = lang
        if !preview, let recovery, !recovery.canSave(in: defaults) {
            message = tr.bindingsReadOnly
            return
        }
        if let key,
           let other = bindings.first(where: { $0.value == key && $0.key != id })?.key,
           let source = sources.first(where: { $0.id == other }) {
            message = tr.alreadyAssigned(key.label(in: currentLang), to: source.name)
            return
        }
        var proposed = bindings
        // An unavailable layout cannot be edited in this window. An explicit
        // reassignment supersedes its old shortcut; otherwise preserve it.
        if let key { proposed = proposed.filter { $0.value != key } }
        proposed[id] = key
        do {
            let text = try BindingCodec.encode(proposed, lang: currentLang)
            endMonitor()
            if !preview, let key {
                apply(proposed)
                if let code = failures[id] {
                    register()
                    message = tr.registerShortcutFailed(key.label(in: currentLang), code: code)
                    return
                }
            }
            bindings = proposed
            imported = 0
            if !preview {
                defaults.set(text, forKey: "bindings")
                recovery = nil
            }
            message = nil
            if key == nil { register() }
            onStatusChange?()
        } catch { message = error.localizedDescription }
    }

    func select(_ id: String) {
        guard !preview, recording == nil else { return }
        pendingSwitch?.cancel()
        checkSerial &+= 1
        let serial = checkSerial
        do {
            if InputSources.currentID() != id { try InputSources.select(id, lang: lang) }
            // TIS may return before a multi-mode input method is active.
            let check = DispatchWorkItem { [weak self] in
                guard let self, serial == self.checkSerial else { return }
                self.refresh()
                if self.current != id {
                    self.onHint?(self.tr.switchBlockedHint, true)
                } else if self.showHint, let source = self.sources.first(where: { $0.id == id }) {
                    self.onHint?(source.name, false)
                }
            }
            pendingSwitch = check
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.18, execute: check)
        } catch { onHint?(error.localizedDescription, true) }
    }
}
