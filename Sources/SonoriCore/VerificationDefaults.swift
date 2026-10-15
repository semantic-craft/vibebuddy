import Foundation

/// UserDefaults interface for SwiftUI/AppKit, with no persistent writes in verification.
public final class VerificationDefaults: UserDefaults, @unchecked Sendable {
    private let lock = NSLock()
    private var values: [String: Any] = [:]
    private var registered: [String: Any] = [:]

    public override func object(forKey key: String) -> Any? {
        lock.withLock { values[key] ?? registered[key] }
    }
    public override func set(_ value: Any?, forKey key: String) {
        willChangeValue(forKey: key)
        lock.withLock { values[key] = value }
        didChangeValue(forKey: key)
        NotificationCenter.default.post(name: UserDefaults.didChangeNotification, object: self)
    }
    public override func set(_ value: Bool, forKey key: String) { set(value as Any, forKey: key) }
    public override func set(_ value: Int, forKey key: String) { set(value as Any, forKey: key) }
    public override func set(_ value: Float, forKey key: String) { set(value as Any, forKey: key) }
    public override func set(_ value: Double, forKey key: String) { set(value as Any, forKey: key) }
    public override func set(_ value: URL?, forKey key: String) { set(value as Any?, forKey: key) }
    public override func removeObject(forKey key: String) { set(nil as Any?, forKey: key) }
    public override func bool(forKey key: String) -> Bool { (object(forKey: key) as? NSNumber)?.boolValue ?? false }
    public override func integer(forKey key: String) -> Int { (object(forKey: key) as? NSNumber)?.intValue ?? 0 }
    public override func float(forKey key: String) -> Float { (object(forKey: key) as? NSNumber)?.floatValue ?? 0 }
    public override func double(forKey key: String) -> Double { (object(forKey: key) as? NSNumber)?.doubleValue ?? 0 }
    public override func string(forKey key: String) -> String? { object(forKey: key) as? String }
    public override func array(forKey key: String) -> [Any]? { object(forKey: key) as? [Any] }
    public override func dictionary(forKey key: String) -> [String: Any]? { object(forKey: key) as? [String: Any] }
    public override func stringArray(forKey key: String) -> [String]? { object(forKey: key) as? [String] }
    public override func data(forKey key: String) -> Data? { object(forKey: key) as? Data }
    public override func url(forKey key: String) -> URL? { object(forKey: key) as? URL }
    public override func register(defaults: [String: Any]) { lock.withLock { registered.merge(defaults) { _, new in new } } }
    public override func dictionaryRepresentation() -> [String: Any] { lock.withLock { registered.merging(values) { _, new in new } } }
    public override func persistentDomain(forName: String) -> [String: Any]? { nil }
    public override func removePersistentDomain(forName: String) { lock.withLock { values.removeAll() } }
    public override func synchronize() -> Bool { true }
}
