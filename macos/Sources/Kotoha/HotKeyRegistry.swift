import AppKit
import Carbon

/// One registry per application, used on the main thread. Only the registered
/// shortcuts are delivered to Kotoha. No global key monitor or event tap is used.
final class HotKeyRegistry {
    var onPress: ((String) -> Void)?

    private static let signature: OSType = 0x4B6F746F // 'Koto'
    private var handler: EventHandlerRef?
    private var registrations: [UInt32: (source: String, ref: EventHotKeyRef)] = [:]
    private var held = Set<UInt32>()
    private var nextID: UInt32 = 0

    deinit {
        removeAll()
        if let handler { RemoveEventHandler(handler) }
    }

    /// Keep working shortcuts active even if one combination is unavailable.
    func replace(with bindings: [String: Shortcut]) -> [String: Int32] {
        removeAll()
        guard !bindings.isEmpty else { return [:] }

        if handler == nil {
            let status = installHandler()
            guard status == noErr else { return bindings.mapValues { _ in status } }
        }

        var failures: [String: OSStatus] = [:]
        for (source, shortcut) in bindings.sorted(by: { $0.key < $1.key }) {
            // Never reuse IDs on reconfiguration. Queued events from the old
            // bindings must not activate a newly assigned input source.
            nextID &+= 1
            let id = EventHotKeyID(signature: Self.signature, id: nextID)
            var ref: EventHotKeyRef?
            let status = RegisterEventHotKey(
                shortcut.keyCode, Self.carbonModifiers(shortcut.modifiers), id,
                GetEventDispatcherTarget(), OptionBits(kEventHotKeyExclusive), &ref
            )
            if status == noErr, let ref {
                registrations[id.id] = (source, ref)
            } else {
                failures[source] = status == noErr ? OSStatus(paramErr) : status
            }
        }
        return failures
    }

    func removeAll() {
        for registration in registrations.values { UnregisterEventHotKey(registration.ref) }
        registrations.removeAll()
        held.removeAll()
    }

    private static func carbonModifiers(_ raw: UInt32) -> UInt32 {
        let flags = NSEvent.ModifierFlags(rawValue: UInt(raw))
        var result: UInt32 = 0
        if flags.contains(.command) { result |= UInt32(cmdKey) }
        if flags.contains(.option)  { result |= UInt32(optionKey) }
        if flags.contains(.control) { result |= UInt32(controlKey) }
        if flags.contains(.shift)   { result |= UInt32(shiftKey) }
        return result
    }

    private func installHandler() -> OSStatus {
        let events = [kEventHotKeyPressed, kEventHotKeyReleased].map {
            EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32($0))
        }
        return InstallEventHandler(GetEventDispatcherTarget(), { _, event, context in
            guard let event, let context else { return OSStatus(eventNotHandledErr) }
            let registry = Unmanaged<HotKeyRegistry>.fromOpaque(context).takeUnretainedValue()
            return registry.receive(event)
        }, events.count, events, Unmanaged.passUnretained(self).toOpaque(), &handler)
    }

    private func receive(_ event: EventRef) -> OSStatus {
        var id = EventHotKeyID()
        let status = GetEventParameter(
            event, EventParamName(kEventParamDirectObject), EventParamType(typeEventHotKeyID),
            nil, MemoryLayout<EventHotKeyID>.size, nil, &id
        )
        guard status == noErr, id.signature == Self.signature,
              let registration = registrations[id.id] else { return OSStatus(eventNotHandledErr) }

        if GetEventKind(event) == UInt32(kEventHotKeyReleased) {
            held.remove(id.id)
        } else if held.insert(id.id).inserted {
            onPress?(registration.source)
        }
        return noErr
    }
}
