import AppKit
import SwiftUI

@main
struct KotohaApp {
    static func main() {
        let app = NSApplication.shared
        let delegate = AppDelegate()
        app.setActivationPolicy(.accessory)
        app.delegate = delegate
        withExtendedLifetime(delegate) { app.run() }
    }
}

private final class AppDelegate: NSObject, NSApplicationDelegate, NSMenuDelegate, NSMenuItemValidation, NSWindowDelegate {
    private var model: SettingsModel!
    private var statusItem: NSStatusItem?
    private var visibilityObservation: NSKeyValueObservation?
    private var updatingVisibility = false
    private var window: NSWindow?
    private var settings: SettingsBridge?
    private let hint = SwitchHint()
    private var workspaceObservers = [NSObjectProtocol]()

    func applicationDidFinishLaunching(_ notification: Notification) {
        model = SettingsModel()
        model.onIconChange = { [weak self] in self?.configureIcon() }
        model.onLanguageChange = { [weak self] in
            guard let self else { return }
            self.installApplicationMenu()
            self.window?.title = self.model.tr.settingsWindowTitle
            self.updateStatus()
        }
        model.onThemeChange = { [weak self] in
            guard let self else { return }
            self.window?.appearance = self.model.themePref.nsAppearance
        }
        model.onStatusChange = { [weak self] in
            self?.updateStatus()
            self?.settings?.modelDidChange()
        }
        model.onHint = { [weak self] text, warning in self?.hint.show(text, warning: warning) }
        configureIcon()
        let center = NSWorkspace.shared.notificationCenter
        for name in [NSWorkspace.didWakeNotification, NSWorkspace.sessionDidBecomeActiveNotification] {
            workspaceObservers.append(center.addObserver(forName: name, object: nil, queue: .main) { [weak self] _ in
                self?.model.refresh(retry: true)
            })
        }
        for name in [NSWorkspace.didTerminateApplicationNotification, NSWorkspace.didLaunchApplicationNotification] {
            workspaceObservers.append(center.addObserver(forName: name, object: nil, queue: .main) { [weak self] note in
                guard let app = note.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication,
                      app.bundleIdentifier == Legacy.bundleID else { return }
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) { [weak self] in
                    self?.model.refresh(retry: true)
                }
            })
        }
        installApplicationMenu()
        if model.firstRun || model.hasInactiveKeys || model.message != nil { showSettings() }
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        if model != nil { showSettings() }
        return true
    }

    func applicationWillTerminate(_ notification: Notification) {
        visibilityObservation?.invalidate()
        visibilityObservation = nil
        settings?.stop()
        settings = nil
        for token in workspaceObservers { NSWorkspace.shared.notificationCenter.removeObserver(token) }
        model?.shutdown()
    }

    func validateMenuItem(_ menuItem: NSMenuItem) -> Bool {
        // Disable top-left app menu shortcuts while capturing a hotkey chord
        // so ⌘R / ⌘W / ⌘M / ⌘Q can be recorded without triggering menu commands.
        if model?.recording != nil, !menuItem.keyEquivalent.isEmpty {
            return false
        }
        return true
    }

    private func installApplicationMenu() {
        let tr = model.tr
        let mainMenu = NSMenu()

        // Application menu ("Kotoha")
        let appRoot = NSMenuItem()
        mainMenu.addItem(appRoot)
        let appMenu = NSMenu(title: "Kotoha")
        let about = appMenu.addItem(withTitle: tr.aboutMenu, action: #selector(showAbout), keyEquivalent: "")
        about.target = self
        appMenu.addItem(.separator())
        let refresh = appMenu.addItem(withTitle: tr.refreshMenu, action: #selector(retry), keyEquivalent: "r")
        refresh.target = self
        appMenu.addItem(.separator())
        appMenu.addItem(withTitle: tr.hideMenu, action: #selector(NSApplication.hide(_:)), keyEquivalent: "h")
        let hideOthers = appMenu.addItem(
            withTitle: tr.hideOthersMenu,
            action: #selector(NSApplication.hideOtherApplications(_:)),
            keyEquivalent: "h"
        )
        hideOthers.keyEquivalentModifierMask = [.command, .option]
        appMenu.addItem(
            withTitle: tr.showAllMenu,
            action: #selector(NSApplication.unhideAllApplications(_:)),
            keyEquivalent: ""
        )
        appMenu.addItem(.separator())
        appMenu.addItem(withTitle: tr.quitMenu, action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        appRoot.submenu = appMenu

        // Window menu
        let windowRoot = NSMenuItem()
        mainMenu.addItem(windowRoot)
        let windowMenu = NSMenu(title: tr.windowMenu)
        windowMenu.addItem(
            withTitle: tr.minimizeMenu,
            action: #selector(NSWindow.performMiniaturize(_:)),
            keyEquivalent: "m"
        )
        windowMenu.addItem(
            withTitle: tr.closeWindowMenu,
            action: #selector(NSWindow.performClose(_:)),
            keyEquivalent: "w"
        )
        windowRoot.submenu = windowMenu
        NSApp.windowsMenu = windowMenu
        NSApp.mainMenu = mainMenu
    }

    @objc private func showAbout() {
        let tr = model.tr
        NSApp.activate(ignoringOtherApps: true)
        NSApp.orderFrontStandardAboutPanel(options: [
            .applicationName: "Kotoha",
            .credits: NSAttributedString(
                string: tr.aboutSummary,
                attributes: [
                    .font: NSFont.systemFont(ofSize: 11),
                    .foregroundColor: NSColor.secondaryLabelColor
                ]
            )
        ])
    }

    private func configureIcon() {
        guard model.showIcon else {
            visibilityObservation?.invalidate()
            visibilityObservation = nil
            if let statusItem {
                updatingVisibility = true
                statusItem.isVisible = false
                updatingVisibility = false
                NSStatusBar.system.removeStatusItem(statusItem)
            }
            statusItem = nil
            return
        }
        if statusItem == nil {
            let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
            item.behavior = .removalAllowed
            item.autosaveName = "KotohaStatusItem"
            updatingVisibility = true
            item.isVisible = true
            updatingVisibility = false
            let menu = NSMenu(title: "Kotoha")
            menu.delegate = self
            item.menu = menu
            visibilityObservation = item.observe(\.isVisible, options: [.new]) { [weak self] observed, _ in
                guard let self, !self.updatingVisibility, !observed.isVisible else { return }
                DispatchQueue.main.async { [weak self] in
                    guard let self, self.model.showIcon else { return }
                    self.model.showIcon = false
                }
            }
            statusItem = item
        }
        updateStatus()
    }

    private static func makeStatusIcon(warning: Bool) -> NSImage {
        if warning,
           let symbol = NSImage(systemSymbolName: "exclamationmark.triangle", accessibilityDescription: "Kotoha") {
            let configured = symbol.withSymbolConfiguration(.init(pointSize: 13.5, weight: .medium)) ?? symbol
            configured.isTemplate = true
            return configured
        }
        let image = NSImage(size: NSSize(width: 18, height: 18), flipped: false) { _ in
            NSColor.black.setStroke()
            let cap = NSBezierPath(roundedRect: NSRect(x: 2.0, y: 2.5, width: 14.0, height: 13.0), xRadius: 3.4, yRadius: 3.4)
            cap.lineWidth = 1.35
            cap.stroke()

            let glyph = NSBezierPath()
            glyph.lineWidth = 1.45
            glyph.lineCapStyle = .round
            glyph.lineJoinStyle = .round
            glyph.move(to: NSPoint(x: 6.4, y: 5.5))
            glyph.line(to: NSPoint(x: 6.4, y: 12.5))
            glyph.move(to: NSPoint(x: 6.6, y: 8.9))
            glyph.line(to: NSPoint(x: 11.3, y: 12.4))
            glyph.move(to: NSPoint(x: 7.9, y: 9.8))
            glyph.line(to: NSPoint(x: 11.5, y: 5.5))
            glyph.stroke()
            return true
        }
        image.isTemplate = true
        return image
    }

    private func updateStatus() {
        guard let button = statusItem?.button else { return }
        let activeSource = model.sources.first(where: { $0.id == model.current })
        button.image = Self.makeStatusIcon(warning: model.hasInactiveKeys)
        if model.showBadge, let badge = activeSource?.badge, !badge.isEmpty {
            button.imagePosition = .imageLeading
            button.font = .monospacedSystemFont(ofSize: 11.5, weight: .medium)
            button.title = " " + badge
        } else {
            button.imagePosition = .imageOnly
            button.title = ""
        }
        button.toolTip = activeSource.map { "Kotoha · " + $0.name } ?? "Kotoha"
    }

    func menuNeedsUpdate(_ menu: NSMenu) {
        model.refresh()
        menu.removeAllItems()
        let tr = model.tr
        let activeLang = model.lang
        let title = menu.addItem(withTitle: "Kotoha", action: nil, keyEquivalent: "")
        title.isEnabled = false
        for source in model.sources {
            let key = model.bindings[source.id]?.label(in: activeLang) ?? ""
            let failed = model.failures[source.id] != nil || model.waitingForKawa.contains(source.id)
            let caption = source.name + (key.isEmpty ? "" : "\t" + key) + (failed ? "  ⚠︎" : "")
            let item = menu.addItem(withTitle: caption, action: #selector(switchSource(_:)), keyEquivalent: "")
            item.target = self
            item.representedObject = source.id
            item.state = model.current == source.id ? .on : .off
        }
        menu.addItem(.separator())
        if model.hasInactiveKeys {
            menu.addItem(withTitle: tr.reRegisterShortcuts, action: #selector(retry), keyEquivalent: "").target = self
        }
        menu.addItem(withTitle: tr.settingsEllipsis, action: #selector(showSettings), keyEquivalent: ",").target = self
        let native = menu.addItem(withTitle: tr.nativeSettingsEllipsis, action: #selector(showNativeSettings), keyEquivalent: ",")
        native.target = self
        native.keyEquivalentModifierMask = [.command, .option]
        native.isAlternate = true
        menu.addItem(.separator())
        menu.addItem(withTitle: tr.quitMenu, action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
    }

    @objc private func retry() { model.refresh(retry: true) }

    @objc private func switchSource(_ sender: NSMenuItem) {
        guard let id = sender.representedObject as? String else { return }
        model.cancelRecording()
        DispatchQueue.main.async { [weak self] in self?.model.select(id) }
    }

    @objc private func showSettings() {
        model.refresh(retry: model.hasInactiveKeys)
        model.refreshLogin()
        if let settings {
            settings.focus()
        } else if window?.isVisible == true || window?.isMiniaturized == true {
            showNativeSettings()
        } else {
            do {
                settings = try SettingsBridge(model: model) { [weak self] ready in
                    self?.settings = nil
                    if !ready { self?.showNativeSettings() }
                }
            } catch {
                showNativeSettings()
            }
        }
    }

    @objc private func showNativeSettings() {
        settings?.stop()
        settings = nil
        model.refreshLogin()
        NSApp.setActivationPolicy(.regular)
        installApplicationMenu()
        if window == nil {
            window = makeSettingsWindow(model: model)
            window?.delegate = self
        }
        window?.title = model.tr.settingsWindowTitle
        window?.appearance = model.themePref.nsAppearance
        if window?.isMiniaturized == true { window?.deminiaturize(nil) }
        NSApp.activate(ignoringOtherApps: true)
        window?.makeKeyAndOrderFront(nil)
    }

    func windowDidBecomeKey(_ notification: Notification) { model.refreshLogin() }
    func windowDidResignKey(_ notification: Notification) { model.cancelRecording() }
    func windowWillClose(_ notification: Notification) {
        model.cancelRecording()
        DispatchQueue.main.async {
            NSApp.setActivationPolicy(.accessory)
        }
    }
}

/// A non-activating, click-through indication. Never takes focus from the editor.
private final class SwitchHint {
    private var panel: NSPanel?
    private var hide: DispatchWorkItem?

    func show(_ text: String, warning: Bool) {
        hide?.cancel()
        panel?.orderOut(nil)
        let screen = NSScreen.screens.first { $0.frame.contains(NSEvent.mouseLocation) } ?? NSScreen.main
        guard let frame = screen?.visibleFrame else { return }
        let view = NSHostingView(rootView: HStack(spacing: 8) {
            Image(systemName: warning ? "exclamationmark.triangle.fill" : "keyboard")
                .font(.system(size: 13, weight: .medium))
                .foregroundStyle(warning ? Color.orange : Color.white.opacity(0.85))
            Text(text).font(.system(size: 14, weight: .medium))
                .foregroundStyle(.white).lineLimit(2)
        }
        .padding(.horizontal, 14).padding(.vertical, 9)
        .background(Color.black.opacity(0.78), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
        .overlay {
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .strokeBorder(Color.white.opacity(0.14), lineWidth: 0.5)
        })
        let size = view.fittingSize
        let rect = NSRect(x: frame.midX - size.width / 2, y: frame.minY + frame.height * 0.14,
                          width: size.width, height: size.height)
        let p = NSPanel(contentRect: rect, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        p.isOpaque = false
        p.hidesOnDeactivate = false
        p.backgroundColor = .clear
        p.ignoresMouseEvents = true
        p.level = .statusBar
        p.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .transient, .ignoresCycle]
        p.contentView = view
        p.orderFrontRegardless()
        panel = p
        let hide = DispatchWorkItem { [weak p] in p?.orderOut(nil) }
        self.hide = hide
        DispatchQueue.main.asyncAfter(deadline: .now() + (warning ? 2.2 : 0.68), execute: hide)
    }
}
