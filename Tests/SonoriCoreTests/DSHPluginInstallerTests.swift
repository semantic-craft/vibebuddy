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
        let fake = root.appendingPathComponent("dsh"), log = root.appendingPathComponent("args"), fail = root.appendingPathComponent("fail")
        // Like an npm/pnpm-installed dsh: a `#!/usr/bin/env node` script whose interpreter sits next to it, not in /usr/bin.
        let node = root.appendingPathComponent("dsh-test-node")
        try Data("#!/usr/bin/env dsh-test-node\n".utf8).write(to: fake)
        try Data("#!/bin/sh\nshift\necho \"$DSH_HOME $*\" > '\(log.path)'\n[ ! -f '\(fail.path)' ] || { cat '\(fail.path)' >&2; echo 'dsh: plugin command failed; diagnostics: x.log'; exit 1; }\n".utf8).write(to: node)
        for file in [fake, node] { try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: file.path) }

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

        try Data("[ERR_PNPM_UNEXPECTED_STORE] Unexpected store location\n".utf8).write(to: fail)
        do { try await installer.uninstall(); XCTFail("dsh failed") }
        catch { XCTAssertEqual(error as? DSHPluginInstaller.Failure, .failed("[ERR_PNPM_UNEXPECTED_STORE] Unexpected store location")) }
        XCTAssertEqual(try String(contentsOf: log, encoding: .utf8), "\(dshHome) plugin --profile desktop remove dsh-sonori\n")
    }

    /// Sonori launched from a shell with `PNPM_HOME` made pnpm pick another store and fail with
    /// ERR_PNPM_UNEXPECTED_STORE on the profile the Harness app installed; dsh gets only a minimal environment.
    func testDshDoesNotInheritPnpmSettings() {
        let home = URL(fileURLWithPath: "/Users/u")
        let environment = DSHPluginInstaller.environment(home: home, dshHome: home.appendingPathComponent(".dsh"),
                                                         dsh: URL(fileURLWithPath: "/Users/u/.local/share/pnpm/dsh"), inherited: [
            "PNPM_HOME": "/Users/u/.local/share/pnpm", "npm_config_store_dir": "/x", "XDG_DATA_HOME": "/y",
            "ANTHROPIC_AUTH_TOKEN": "secret", "https_proxy": "http://127.0.0.1:7890", "HOME": "/elsewhere"])
        XCTAssertEqual(environment, ["HOME": "/Users/u", "DSH_HOME": "/Users/u/.dsh", "PATH": "/Users/u/.local/share/pnpm:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin",
                                     "https_proxy": "http://127.0.0.1:7890"])
    }
}
