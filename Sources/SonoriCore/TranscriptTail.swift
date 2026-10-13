import Foundation

/// A bounded JSONL window. Never decodes a sliced UTF-8/JSON record. Byte offsets
/// are absolute, so moving the tail window cannot change an existing report ID.
enum TranscriptTail {
    static let limit = 128 * 1024
    private final class Observation: NSObject {
        let size: UInt64
        let inode: UInt64
        init(size: UInt64, inode: UInt64) { self.size = size; self.inode = inode }
    }
    // Bounded per-process cursor cache; replacement/truncation starts a new tail.
    nonisolated(unsafe) private static let observations: NSCache<NSString, Observation> = {
        let cache = NSCache<NSString, Observation>(); cache.countLimit = 1024; return cache
    }()
    struct Window {
        var data: Data
        var offset: UInt64
        var truncated: Bool
    }
    static func read(_ url: URL) throws -> Window {
        let handle = try FileHandle(forReadingFrom: url)
        defer { try? handle.close() }
        let size = try handle.seekToEnd()
        let inode = ((try FileManager.default.attributesOfItem(atPath: url.path))[.systemFileNumber] as? NSNumber)?.uint64Value ?? 0
        let previous = observations.object(forKey: url.path as NSString)
        let anchor = previous.flatMap { $0.inode == inode && $0.size <= size ? $0.size : nil } ?? size
        let start = anchor > UInt64(limit) ? anchor - UInt64(limit) : 0
        // Keep a 128 KiB overlap plus ALL new bytes, so a busy source cannot hide
        // an intervening completion behind its newest 128 KiB. Fail explicitly
        // rather than silently skipping a burst beyond the former adapter limit.
        guard size - start <= 64 * 1024 * 1024 else { throw CodexSourceFailure.tooLarge }
        try handle.seek(toOffset: start)
        var data = try handle.read(upToCount: Int(size - start)) ?? Data()
        guard data.count == Int(size - start) else { throw CodexSourceFailure.malformed }
        observations.setObject(Observation(size: size, inode: inode), forKey: url.path as NSString)
        var offset = start
        if start > 0 {
            // Conservatively discard the first line even when the cut happens to
            // land at its first byte; no read outside the 128 KiB budget is needed.
            if let newline = data.firstIndex(of: 10) {
                let count = data.distance(from: data.startIndex, to: newline) + 1
                offset += UInt64(count); data = Data(data.dropFirst(count))
            } else { offset += UInt64(data.count); data = Data() }
        }
        return Window(data: data, offset: offset, truncated: start > 0)
    }
}
