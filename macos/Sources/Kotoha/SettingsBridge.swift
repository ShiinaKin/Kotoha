import AppKit
import ServiceManagement

/// One child per settings window. The tray process alone owns preferences,
/// global shortcuts and input methods. See ui/PROTOCOL.md for the wire format.
final class SettingsBridge {
    private let model: SettingsModel
    private let didClose: (Bool) -> Void
    private let process = Process()
    private let writer = DispatchQueue(label: "Kotoha.settings.writer")
    private let input: FileHandle
    private var activationObserver: NSObjectProtocol?
    private var ready = false
    private var stopped = false
    private var updateScheduled = false
    private var lastSnapshot = ""

    init(model: SettingsModel, didClose: @escaping (Bool) -> Void) throws {
        self.model = model
        self.didClose = didClose
        let requests = Pipe(), replies = Pipe()
        input = requests.fileHandleForWriting
        // A close between scheduling and writing must not terminate the host.
        guard fcntl(input.fileDescriptor, F_SETNOSIGPIPE, 1) == 0 else {
            throw SettingsError(model.tr.pipeOpenError)
        }
        process.executableURL = Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/Kotoha Settings.app/Contents/MacOS/kotoha-settings")
        process.arguments = ["--host"]
        process.standardInput = requests
        process.standardOutput = replies
        try process.run()

        // Drain the pipe through EOF, including any last command sent just
        // before the window closed. Neither reads nor writes block AppKit.
        Task { @MainActor [weak self, output = replies.fileHandleForReading] in
            do {
                for try await line in output.bytes.lines {
                    guard let self, !self.stopped else { return }
                    self.handle(line)
                }
            } catch { /* A broken pipe closes this session as well. */ }
            self?.finish()
        }
        activationObserver = NSWorkspace.shared.notificationCenter.addObserver(
            forName: NSWorkspace.didActivateApplicationNotification, object: nil, queue: .main
        ) { [weak self] note in
            guard let self, let app = note.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication,
                  app.processIdentifier == self.process.processIdentifier else { return }
            self.model.refreshLogin()
            self.modelDidChange()
        }
        sendSnapshot()
        DispatchQueue.main.asyncAfter(deadline: .now() + 12) { [weak self] in
            if self?.ready == false { self?.finish() }
        }
    }

    func focus() {
        send("focus\n")
        sendSnapshot()
    }

    // Registration and preference updates can trigger several callbacks in
    // the same turn. Only publish the final, committed model to the helper.
    func modelDidChange() {
        guard !stopped, !updateScheduled else { return }
        updateScheduled = true
        DispatchQueue.main.async { [weak self] in
            guard let self, !self.stopped else { return }
            self.updateScheduled = false
            self.sendSnapshot(ifChanged: true)
        }
    }

    func stop() {
        guard !stopped else { return }
        stopped = true
        if let activationObserver { NSWorkspace.shared.notificationCenter.removeObserver(activationObserver) }
        model.cancelRecording()
        writer.async { [input] in try? input.close() }
        if process.isRunning { process.terminate() }
    }

    private func finish() {
        guard !stopped else { return }
        stop()
        didClose(ready)
    }

    private func send(_ text: String) {
        guard !stopped else { return }
        writer.async { [input] in try? input.write(contentsOf: Data(text.utf8)) }
    }

    private func sendSnapshot(ifChanged: Bool = false) {
        let activeLang = model.lang
        let tr = model.tr
        let (tone, message) = notice(tr: tr)
        let login = model.loginStatus == .requiresApproval ? "2" : (model.loginStatus == .enabled ? "1" : "0")
        var text = row([
            "state",
            "macos",
            model.languagePref.rawValue,
            activeLang.rawValue,
            model.themePref.rawValue,
            model.showIcon ? "1" : "0",
            model.showBadge ? "1" : "0",
            model.showHint ? "1" : "0",
            login,
            tone,
            message
        ])
        for source in model.sources {
            let id = source.id, key = model.bindings[id]
            let issue = model.waitingForKawa.contains(id)
                ? tr.waitingForKawaIssue
                : (model.failures[id] == nil ? "" : tr.registrationFailedIssue)
            text += row([
                "source",
                id,
                source.name,
                source.language(in: activeLang),
                source.badge,
                key?.canonical ?? "",
                key?.label(in: activeLang) ?? "",
                model.current == id ? "1" : "0",
                issue
            ])
        }
        text += "end\n"
        if ifChanged && text == lastSnapshot { return }
        lastSnapshot = text
        send(text)
    }

    private func row(_ fields: [String]) -> String {
        fields.map {
            $0.replacingOccurrences(of: "\t", with: " ").replacingOccurrences(of: "\r", with: " ")
                .replacingOccurrences(of: "\n", with: " ")
        }.joined(separator: "\t") + "\n"
    }

    private func notice(tr: L10n) -> (String, String) {
        if let message = model.message { return ("error", message) }
        if !model.waitingForKawa.isEmpty {
            return ("warning", tr.kawaRunningNotice(model.waitingForKawa.count))
        }
        if !model.failures.isEmpty { return ("warning", tr.partialFailuresNotice) }
        if !model.showIcon { return ("info", tr.reopenToAccessSettingsNotice) }
        if model.imported > 0 { return ("ok", tr.importedFromKawaNotice(model.imported)) }
        return ("", "")
    }

    private func handle(_ line: String) {
        let fields = line.components(separatedBy: "\t")
        guard let command = fields.first else { return }
        let value = fields.count > 1 ? fields[1] : ""
        let validID = model.sources.contains { $0.id == value }
        switch command {
        case "ready":
            ready = true
            return
        case "record" where validID:
            model.beginRecording(value, external: true)
        case "cancel":
            model.cancelRecording()
        case "set", "set-mac", "clear":
            // Unlike the native recorder, the shared window finishes even
            // when validation fails. Restore the old global keys in that case.
            let activeLang = model.lang
            let tr = model.tr
            if !validID {
                model.message = tr.sourceNotFound
            } else if command == "clear" {
                model.setShortcut(nil, for: value)
            } else if command == "set-mac", fields.count == 4,
                      let code = UInt32(fields[2]), let flags = UInt32(fields[3]) {
                let key = Shortcut(keyCode: code, modifiers: flags)
                if key.canonical != nil { model.setShortcut(key, for: value) }
                else { model.message = tr.invalidRecordedShortcut }
            } else if command == "set", fields.count == 3, let key = try? BindingCodec.decode("key = " + fields[2], lang: activeLang)["key"] {
                model.setShortcut(key, for: value)
            } else {
                model.message = tr.invalidRecordedShortcut
            }
            model.cancelRecording(keepingMessage: true)
        case "select" where validID:
            model.cancelRecording()
            model.select(value)
        case "refresh":
            model.refresh(retry: true)
            model.refreshLogin()
        case "lang":
            if let pref = LanguagePreference(rawValue: value) {
                model.languagePref = pref
            }
        case "theme":
            if let pref = ThemePreference(rawValue: value) {
                model.themePref = pref
            }
        case "icon" where value == "0" || value == "1":
            model.showIcon = value == "1"
        case "badge" where value == "0" || value == "1":
            model.showBadge = value == "1"
        case "hint" where value == "0" || value == "1":
            model.showHint = value == "1"
        case "login" where value == "2":
            SMAppService.openSystemSettingsLoginItems()
        case "login" where value == "0" || value == "1":
            model.setLogin(value == "1")
        case "quit":
            NSApp.terminate(nil)
            return
        default:
            return
        }
        sendSnapshot()
    }
}
