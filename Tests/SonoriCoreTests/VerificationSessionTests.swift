import XCTest
@testable import SonoriCore

@MainActor final class VerificationSessionTests: XCTestCase {
    func testCleanupRemovesOnlyOwnedScratchAndPreferencesAndCanRepeat() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: root) }
        let caller = root.appendingPathComponent("caller-data")
        try Data("keep".utf8).write(to: caller)
        let session = try VerificationSession(temporaryRoot: root)
        _ = session.storeLease // The App reuses this lease instead of trying another flock.
        session.defaults.set("test", forKey: "smoke-value")
        session.defaults.synchronize()
        try Data("temporary".utf8).write(to: session.directory.appendingPathComponent("inbox-v1.json"))
        try session.cleanup()
        try session.cleanup()
        XCTAssertFalse(FileManager.default.fileExists(atPath: session.directory.path))
        let preference = FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/Preferences/" + session.domain + ".plist")
        XCTAssertFalse(FileManager.default.fileExists(atPath: preference.path))
        XCTAssertTrue(session.defaults.persistentDomain(forName: session.domain)?.isEmpty != false)
        XCTAssertEqual(try String(contentsOf: caller, encoding: .utf8), "keep")
    }

    func testRecoveryPreservesActiveAndUnmarkedDirectoriesThenReclaimsAbandonedSession() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: root) }
        let unmarked = root.appendingPathComponent(VerificationSession.prefix + UUID().uuidString)
        try FileManager.default.createDirectory(at: unmarked, withIntermediateDirectories: true)
        let (directory, domain) = try autoreleasepool {
            let active = try VerificationSession(temporaryRoot: root)
            active.defaults.set("recover", forKey: "value")
            active.defaults.synchronize()
            try VerificationSession.recover(in: root)
            XCTAssertTrue(FileManager.default.fileExists(atPath: active.directory.path))
            return (active.directory, active.domain)
        } // Release the lease, like a process that exited without cleanup.
        try VerificationSession.recover(in: root)
        XCTAssertFalse(FileManager.default.fileExists(atPath: directory.path))
        XCTAssertTrue(FileManager.default.fileExists(atPath: unmarked.path))
        XCTAssertFalse(FileManager.default.fileExists(atPath: FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Library/Preferences/" + domain + ".plist").path))
    }

    func testPreferencesRemainInMemoryBeforeCleanupForEveryUsedValueType() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: root) }
        let session = try VerificationSession(temporaryRoot: root)
        let defaults: UserDefaults = session.defaults
        defaults.register(defaults: ["registered": true])
        defaults.set(true, forKey: "bool")
        defaults.set(7, forKey: "int")
        defaults.set(0.5, forKey: "double")
        defaults.set(["a"], forKey: "array")
        defaults.set(Data([1]), forKey: "data")
        defaults.set("text", forKey: "string")
        XCTAssertTrue(defaults.bool(forKey: "registered"))
        XCTAssertTrue(defaults.bool(forKey: "bool"))
        XCTAssertEqual(defaults.integer(forKey: "int"), 7)
        XCTAssertEqual(defaults.double(forKey: "double"), 0.5)
        XCTAssertEqual(defaults.stringArray(forKey: "array"), ["a"])
        XCTAssertEqual(defaults.data(forKey: "data"), Data([1]))
        XCTAssertEqual(defaults.string(forKey: "string"), "text")
        defaults.synchronize()
        let preference = FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/Preferences/" + session.domain + ".plist")
        XCTAssertFalse(FileManager.default.fileExists(atPath: preference.path))
        try session.cleanup()
    }

    func testChangedMarkerRefusesCleanup() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: root) }
        let session = try VerificationSession(temporaryRoot: root)
        try Data("{}".utf8).write(to: session.directory.appendingPathComponent("verification-session.json"))
        XCTAssertThrowsError(try session.cleanup())
        XCTAssertTrue(FileManager.default.fileExists(atPath: session.directory.path))
    }
}
