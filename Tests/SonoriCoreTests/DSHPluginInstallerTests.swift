import XCTest
@testable import SonoriCore

final class DSHPluginInstallerTests: XCTestCase {
    /// The settings button runs the user's `dsh` with the desktop profile and a stable `link:` copy,
    /// and reports a missing `dsh`, an uninitialized profile and dsh's own failure instead of pretending success.
    func testInstallRunsDshAgainstDesktopProfileAndReportsFailures() async throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriDSH-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        let home = root.appendingPathComponent("home"), source = root.appendingPathComponent("plugin")
        try FileManager.default.createDirectory(at: source, withIntermediateDirectories: true)
        try Data("{}".utf8).write(to: source.appendingPathComponent("package.json"))
        let fake = root.appendingPathComponent("dsh"), log = root.appendingPathComponent("args")
        try Data("#!/bin/sh\necho \"$DSH_HOME $*\" > '\(log.path)'\n[ -z \"$FAIL\" ] || { echo 'pnpm noise'; echo \"$FAIL\" >&2; exit 1; }\n".utf8).write(to: fake)
        try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: fake.path)

        do { try await DSHPluginInstaller(home: home, candidates: [root.appendingPathComponent("missing")]).install(from: source); XCTFail("no dsh") }
        catch { XCTAssertEqual(error as? DSHPluginInstaller.Failure, .dshMissing) }
        let installer = DSHPluginInstaller(home: home, candidates: [root.appendingPathComponent("missing"), fake])
        do { try await installer.install(from: source); XCTFail("no profile") }
        catch { XCTAssertEqual(error as? DSHPluginInstaller.Failure, .profileMissing) }
        XCTAssertFalse(FileManager.default.fileExists(atPath: log.path), "dsh is not run before the profile exists")

        let manifest = home.appendingPathComponent(".dsh/profiles/desktop/package.json")
        try FileManager.default.createDirectory(at: manifest.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data(#"{"dependencies":{}}"#.utf8).write(to: manifest)
        try await installer.install(from: source)
        let dshHome = home.appendingPathComponent(".dsh").path
        XCTAssertEqual(try String(contentsOf: log, encoding: .utf8), "\(dshHome) plugin --profile desktop add link:\(installer.pluginDirectory.path)\n")
        XCTAssertTrue(FileManager.default.fileExists(atPath: installer.pluginDirectory.appendingPathComponent("package.json").path))
        XCTAssertFalse(installer.isInstalled(), "installed state comes from the profile dsh wrote, not from the attempt")
        try Data(#"{"dependencies":{"dsh-sonori":"link:x"}}"#.utf8).write(to: manifest)
        XCTAssertTrue(installer.isInstalled())

        setenv("FAIL", "ERR_PNPM_FETCH network down", 1); defer { unsetenv("FAIL") }
        do { try await installer.uninstall(); XCTFail("dsh failed") }
        catch { XCTAssertEqual(error as? DSHPluginInstaller.Failure, .failed("ERR_PNPM_FETCH network down")) }
        XCTAssertEqual(try String(contentsOf: log, encoding: .utf8), "\(dshHome) plugin --profile desktop remove dsh-sonori\n")
    }
}
