import Foundation

public enum HookToken {
    public static func read(_ url: URL) throws -> String {
        guard url.resolvingSymlinksInPath() == url.standardizedFileURL,
              (try? url.resourceValues(forKeys: [.isRegularFileKey]))?.isRegularFile == true else { throw HookFailure.invalid }
        let handle = try FileHandle(forReadingFrom: url); defer { try? handle.close() }
        let bytes = try handle.read(upToCount: 257) ?? Data()
        guard let text = String(data: bytes, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines),
              (32...256).contains(text.utf8.count), text.utf8.allSatisfy({ $0 > 32 && $0 < 127 }) else { throw HookFailure.invalid }
        return text
    }
    public static func loadOrCreate(in directory: URL) throws -> String {
        let url = directory.appendingPathComponent("hook-token")
        if FileManager.default.fileExists(atPath: url.path) { return try read(url) }
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let token = UUID().uuidString + UUID().uuidString
        // Exclusive creation prevents replacing a concurrently generated token.
        let fd = open(url.path, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW, 0o600)
        guard fd >= 0 else { return try read(url) }
        let handle = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        try handle.write(contentsOf: Data(token.utf8)); try handle.synchronize(); try handle.close()
        return token
    }
}
