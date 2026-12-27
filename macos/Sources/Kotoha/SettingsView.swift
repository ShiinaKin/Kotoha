import SwiftUI
import ServiceManagement

func makeSettingsWindow(model: SettingsModel) -> NSWindow {
    let controller = NSHostingController(rootView: SettingsView(model: model))
    controller.sizingOptions = [.preferredContentSize, .minSize, .maxSize]
    let window = NSWindow(contentViewController: controller)
    window.styleMask = [.titled, .closable, .miniaturizable]
    window.title = model.tr.settingsWindowTitle
    window.appearance = model.themePref.nsAppearance
    window.isReleasedWhenClosed = false
    window.isRestorable = false
    window.setContentSize(controller.view.fittingSize)
    window.center()
    return window
}

struct SettingsView: View {
    @ObservedObject var model: SettingsModel
    @Environment(\.colorScheme) private var scheme
    private var sourceHeight: CGFloat { CGFloat(max(1, min(5, model.sources.count))) * 46 }

    var body: some View {
        let tr = model.tr
        let activeLang = model.lang
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 6) {
                Text(tr.inputSourcesSection)
                    .font(.system(size: 11.5, weight: .semibold))
                    .foregroundStyle(.secondary)
                Spacer()
                Text(model.recording == nil ? tr.shortcutColumn : tr.recordingHeaderHint)
                    .font(.system(size: 11.5))
                    .foregroundStyle(.secondary)
                Button { model.refresh(retry: true) } label: {
                    Image(systemName: "arrow.clockwise")
                        .font(.system(size: 11.5, weight: .medium))
                        .frame(width: 20, height: 20)
                }
                .buttonStyle(.borderless)
                .help(tr.refreshTooltip)
                .accessibilityLabel(tr.refreshMenu)
            }
            .padding(.horizontal, 3)
            .padding(.bottom, 5)

            Group {
                if model.sources.isEmpty {
                    Text(tr.noInputSources)
                        .font(.system(size: 12))
                        .foregroundStyle(.secondary)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                } else if model.sources.count <= 5 {
                    sourceList(activeLang: activeLang, tr: tr)
                } else {
                    ScrollView { sourceList(activeLang: activeLang, tr: tr) }
                }
            }
            .frame(height: sourceHeight)
            .panel(scheme: scheme)

            statusRow(tr: tr)
                .frame(minHeight: 24)
                .padding(.top, 6)
                .padding(.bottom, 8)
                .padding(.horizontal, 3)

            Text(tr.generalSection)
                .font(.system(size: 11.5, weight: .semibold))
                .foregroundStyle(.secondary)
                .padding(.horizontal, 3)
                .padding(.bottom, 5)

            VStack(spacing: 0) {
                HStack(spacing: 10) {
                    Text(tr.languageLabel).font(.system(size: 13))
                    Spacer()
                    Picker(tr.languageLabel, selection: $model.languagePref) {
                        ForEach(LanguagePreference.allCases) { option in
                            Text(option.title(in: activeLang)).tag(option)
                        }
                    }
                    .labelsHidden()
                    .pickerStyle(.segmented)
                    .controlSize(.small)
                    .fixedSize()
                }
                .padding(.horizontal, 12)
                .frame(height: 36)

                Divider().padding(.leading, 12)
                HStack(spacing: 10) {
                    Text(tr.themeLabel).font(.system(size: 13))
                    Spacer()
                    Picker(tr.themeLabel, selection: $model.themePref) {
                        ForEach(ThemePreference.allCases) { option in
                            Text(option.title(in: activeLang)).tag(option)
                        }
                    }
                    .labelsHidden()
                    .pickerStyle(.segmented)
                    .controlSize(.small)
                    .fixedSize()
                }
                .padding(.horizontal, 12)
                .frame(height: 36)

                Divider().padding(.leading, 12)
                settingRow(tr.showMenuBarIcon, isOn: $model.showIcon)

                Divider().padding(.leading, 12)
                settingRow(
                    tr.showMenuBarBadge,
                    isOn: Binding(
                        get: { model.showBadge && model.showIcon },
                        set: { model.showBadge = $0 }
                    ),
                    enabled: model.showIcon
                )

                Divider().padding(.leading, 12)
                settingRow(tr.showSwitchHint, isOn: $model.showHint)

                Divider().padding(.leading, 12)
                if model.loginStatus == .requiresApproval {
                    HStack {
                        Text(tr.loginApprovalNeeded).font(.system(size: 13))
                        Spacer()
                        Button(tr.openLoginItems) { SMAppService.openSystemSettingsLoginItems() }
                            .controlSize(.small)
                    }
                    .padding(.horizontal, 12)
                    .frame(height: 36)
                } else {
                    settingRow(tr.launchAtLogin, isOn: Binding(
                        get: { model.loginStatus == .enabled },
                        set: { model.setLogin($0) }
                    ))
                }
            }
            .panel(scheme: scheme)

            HStack {
                Text("Kotoha \(Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "1.0.0")")
                    .foregroundStyle(.secondary)
                    .font(.system(size: 11))
                Spacer()
                Button(tr.quitMenu) { NSApp.terminate(nil) }
                    .buttonStyle(.plain)
                    .font(.system(size: 11.5))
                    .foregroundStyle(.secondary)
            }
            .padding(.top, 10)
            .padding(.horizontal, 3)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 12)
        .frame(width: 468)
        .background(Color(nsColor: .windowBackgroundColor))
    }

    @ViewBuilder
    private func statusRow(tr: L10n) -> some View {
        if let message = model.message {
            notice(message, warning: true)
        } else if model.recording != nil {
            notice(tr.recordingPausedNotice)
        } else if !model.waitingForKawa.isEmpty {
            notice(tr.kawaRunningNotice(model.waitingForKawa.count), warning: true)
        } else if !model.failures.isEmpty {
            HStack(spacing: 6) {
                Image(systemName: "exclamationmark.triangle.fill")
                    .font(.system(size: 11.5))
                    .foregroundStyle(.orange)
                Text(tr.partialFailuresNotice)
                    .font(.system(size: 11.5))
                    .foregroundStyle(.orange)
                    .lineLimit(1)
                Spacer()
                Button(tr.retry) { model.refresh(retry: true) }
                    .controlSize(.mini)
            }
        } else if !model.showIcon {
            notice(tr.reopenToAccessSettingsNotice)
        } else if model.imported > 0 {
            notice(tr.importedFromKawaNotice(model.imported))
        } else {
            EmptyView()
        }
    }

    private func sourceList(activeLang: AppLanguage, tr: L10n) -> some View {
        VStack(spacing: 0) {
            ForEach(model.sources, id: \.id) { source in
                sourceRow(source, activeLang: activeLang, tr: tr)
                    .frame(height: 46)
                    .overlay(alignment: .bottom) {
                        if model.sources.last?.id != source.id {
                            Divider().padding(.leading, 46)
                        }
                    }
            }
        }
    }

    private func sourceRow(_ source: InputSource, activeLang: AppLanguage, tr: L10n) -> some View {
        let active = source.id == model.current
        let editing = source.id == model.recording
        let key = model.bindings[source.id]
        let localizedLanguage = source.language(in: activeLang)
        let badgeBg: Color = active
            ? (scheme == .dark ? Color.white.opacity(0.88) : Color.primary.opacity(0.86))
            : Color.secondary.opacity(0.12)
        let badgeFg: Color = active
            ? (scheme == .dark ? Color.black : Color.white)
            : Color.secondary

        return HStack(spacing: 8) {
            Button { model.select(source.id) } label: {
                HStack(spacing: 10) {
                    Text(source.badge)
                        .font(.system(size: 12, weight: .semibold, design: .rounded))
                        .frame(width: 24, height: 24)
                        .foregroundStyle(badgeFg)
                        .background(badgeBg, in: RoundedRectangle(cornerRadius: 5, style: .continuous))
                    VStack(alignment: .leading, spacing: 1) {
                        HStack(spacing: 6) {
                            Text(source.name)
                                .font(.system(size: 13, weight: .medium))
                                .lineLimit(1)
                            if active {
                                Text(tr.activeInputSource)
                                    .font(.system(size: 10.5))
                                    .foregroundStyle(.secondary)
                                    .padding(.horizontal, 5)
                                    .padding(.vertical, 1)
                                    .background(Color.secondary.opacity(0.12), in: RoundedRectangle(cornerRadius: 4))
                            }
                        }
                        if !localizedLanguage.isEmpty {
                            Text(localizedLanguage)
                                .font(.system(size: 11))
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                        }
                    }
                    Spacer(minLength: 0)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help(tr.switchTo(source.name))

            if model.waitingForKawa.contains(source.id), !editing {
                Image(systemName: "pause.circle")
                    .font(.system(size: 12))
                    .foregroundStyle(.orange)
                    .help(tr.autoEnableAfterKawa)
            } else if let error = model.failures[source.id], !editing {
                Image(systemName: "exclamationmark.triangle.fill")
                    .font(.system(size: 12))
                    .foregroundStyle(.orange)
                    .help(tr.registrationFailedCode(error))
            }

            Button { model.beginRecording(source.id) } label: {
                Text(editing ? tr.pressShortcut : (key?.label(in: activeLang) ?? tr.recordShortcut))
                    .font(.system(size: 12, weight: .medium))
                    .foregroundStyle(editing ? Color.accentColor : (key == nil ? Color.secondary : Color.primary))
                    .padding(.horizontal, 8)
                    .frame(minWidth: 84, minHeight: 25)
                    .background(
                        Color(nsColor: .controlBackgroundColor),
                        in: RoundedRectangle(cornerRadius: 5, style: .continuous)
                    )
                    .overlay {
                        RoundedRectangle(cornerRadius: 5, style: .continuous)
                            .strokeBorder(editing ? Color.accentColor : Color.secondary.opacity(0.24), lineWidth: 1)
                    }
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help(tr.recordTooltip)
            .accessibilityLabel(tr.setShortcutFor(source.name))

            Button {
                if editing { model.cancelRecording() }
                else { model.setShortcut(nil, for: source.id) }
            } label: {
                Image(systemName: "xmark")
                    .font(.system(size: 10, weight: .semibold))
                    .foregroundStyle(.tertiary)
                    .frame(width: 18, height: 18)
            }
            .buttonStyle(.plain)
            .help(editing ? tr.cancel : tr.clearShortcut)
            .accessibilityLabel(editing ? tr.cancel : tr.clearShortcutFor(source.name))
            .disabled(!editing && key == nil)
            .opacity(editing || key != nil ? 1 : 0)
        }
        .padding(.horizontal, 12)
    }

    private func settingRow(_ title: String, isOn: Binding<Bool>, enabled: Bool = true) -> some View {
        HStack(spacing: 10) {
            Text(title)
                .font(.system(size: 13))
                .foregroundStyle(enabled ? .primary : .secondary)
            Spacer()
            Toggle(title, isOn: isOn)
                .labelsHidden()
                .toggleStyle(.switch)
                .controlSize(.small)
                .disabled(!enabled)
        }
        .padding(.horizontal, 12)
        .frame(height: 36)
    }

    private func notice(_ text: String, warning: Bool = false) -> some View {
        HStack(spacing: 6) {
            Image(systemName: warning ? "exclamationmark.triangle.fill" : "info.circle")
                .font(.system(size: 11.5))
            Text(text)
                .font(.system(size: 11.5))
                .lineLimit(2)
        }
        .foregroundStyle(warning ? Color.orange : Color.secondary)
    }
}

private extension View {
    func panel(scheme: ColorScheme) -> some View {
        background(
            scheme == .dark
                ? Color.white.opacity(0.05)
                : Color(nsColor: .controlBackgroundColor),
            in: RoundedRectangle(cornerRadius: 8, style: .continuous)
        )
        .overlay {
            RoundedRectangle(cornerRadius: 8, style: .continuous)
                .strokeBorder(Color.primary.opacity(scheme == .dark ? 0.10 : 0.09), lineWidth: 1)
        }
        .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
    }
}
