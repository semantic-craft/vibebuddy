import Foundation

/// A hard entry bound, unlike NSCache's advisory countLimit. Pure memoization only:
/// eviction must never discard durable identity, delivery state, or user choices.
final class BoundedCache<Key: Hashable & Sendable, Value: Sendable>: @unchecked Sendable {
    private let lock = NSLock()
    private let capacity: Int
    private var values: [Key: Value] = [:]
    private var order: [Key] = []
    init(capacity: Int) { precondition(capacity > 0); self.capacity = capacity }
    var count: Int { lock.withLock { values.count } }
    func value(for key: Key) -> Value? { lock.withLock { values[key] } }
    func insert(_ value: Value, for key: Key) {
        lock.withLock {
            if values[key] == nil {
                if order.count == capacity { values.removeValue(forKey: order.removeFirst()) }
                order.append(key)
            }
            values[key] = value
        }
    }
}
