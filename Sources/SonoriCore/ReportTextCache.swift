import Foundation
import CryptoKit

/// Only digests and bounded outcomes live here; no persistence or inbox access.
public actor ReportTextCache {
    public static let shared = ReportTextCache()
    private struct Entry { let result: Result<ProcessedText, TextProcessingFailure>; let expiry: Date }
    private var entries: [String: Entry] = [:]
    private var order: [String] = []
    private var pending: [String: Task<ProcessedText, Error>] = [:]
    private let now: @Sendable () -> Date
    public init(now: @escaping @Sendable () -> Date = { Date() }) { self.now = now }
    public static func fingerprint(_ fields: [String]) -> String {
        SHA256.hash(data: Data(fields.map { "\($0.utf8.count):\($0)" }.joined().utf8)).map { String(format: "%02x", $0) }.joined()
    }
    public func value(for id: String, cacheFailures: Bool = true, generate: @escaping @Sendable () async throws -> ProcessedText) async throws -> ProcessedText {
        try Task.checkCancellation()
        if let entry = entries[id], entry.expiry > now() { return try entry.result.get() }
        if let task = pending[id] { let value = try await task.value; try Task.checkCancellation(); return value }
        guard pending.count < 3 else { throw TextProcessingFailure.rejected }
        let task = Task { try await generate() }
        pending[id] = task
        let result: Result<ProcessedText, TextProcessingFailure>
        do {
            result = .success(try await withTaskCancellationHandler {
                try await task.value
            } onCancel: { task.cancel() })
        }
        catch is CancellationError { pending[id] = nil; throw CancellationError() }
        catch { result = .failure(error as? TextProcessingFailure ?? .network) }
        pending[id] = nil
        entries = entries.filter { $0.value.expiry > now() }
        order.removeAll { entries[$0] == nil || $0 == id }
        let ttl: TimeInterval = if case .success = result { 900 } else { 15 }
        if case .failure = result, !cacheFailures {
            try Task.checkCancellation()
            return try result.get()
        }
        entries[id] = Entry(result: result, expiry: now().addingTimeInterval(ttl)); order.append(id)
        while order.count > 64 { entries[order.removeFirst()] = nil }
        try Task.checkCancellation()
        return try result.get()
    }
}
