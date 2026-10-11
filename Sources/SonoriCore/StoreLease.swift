import Foundation
import Darwin

/// Prevent two launched app processes from writing the same snapshot concurrently.
public final class StoreLease: @unchecked Sendable {
    private let descriptor: Int32
    public enum Failure: Error { case alreadyOpen, cannotLock }
    public init(directory: URL) throws {
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        descriptor = open(directory.appendingPathComponent("writer.lock").path, O_CREAT | O_RDWR, S_IRUSR | S_IWUSR)
        guard descriptor >= 0 else { throw Failure.cannotLock }
        guard flock(descriptor, LOCK_EX | LOCK_NB) == 0 else {
            close(descriptor); throw Failure.alreadyOpen
        }
    }
    deinit { flock(descriptor, LOCK_UN); close(descriptor) }
}
