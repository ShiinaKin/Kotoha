import Foundation

enum Legacy {
    static let bundleID = "net.noraesae.Kawa"

    static var preferences: [String: Any] {
        UserDefaults.standard.persistentDomain(forName: bundleID) ?? [:]
    }

    // Parse the archived fields as plain property-list data. Never instantiate
    // a class from an old, third-party NSKeyedArchiver payload.
    static func shortcut(in data: Data) -> Shortcut? {
        guard data.count <= 16384,
              let root = try? PropertyListSerialization.propertyList(from: data, format: nil) as? [String: Any],
              root["$archiver"] as? String == "NSKeyedArchiver",
              let objects = root["$objects"] as? [Any], objects.count >= 3,
              let type = objects[2] as? [String: Any], type["$classname"] as? String == "MASShortcut",
              let fields = objects[1] as? [String: Any],
              let keyCode = fields["KeyCode"] as? UInt32, let raw = fields["ModifierFlags"] as? UInt32
        else { return nil }
        let result = Shortcut(keyCode: keyCode, modifiers: raw)
        return result.canonical == nil ? nil : result
    }

    static func bindings(for sources: [InputSource], from values: [String: Any]) -> [String: Shortcut] {
        var result = [String: Shortcut]()
        var used = Set<Shortcut>()
        for source in sources {
            let id = source.id.replacingOccurrences(of: ".", with: "-")
            guard let data = values[id] as? Data, let key = shortcut(in: data),
                  used.insert(key).inserted else { continue }
            result[source.id] = key
        }
        return result
    }
}
