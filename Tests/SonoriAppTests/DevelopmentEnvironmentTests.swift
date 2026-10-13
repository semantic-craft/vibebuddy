import XCTest
@testable import SonoriApp

final class DevelopmentEnvironmentTests: XCTestCase {
    private func overlay(direnv script: String?) throws -> [String: String] {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("sonori dev \(UUID().uuidString)")
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: root) }
        let direnv = root.appendingPathComponent("fake direnv")
        if let script {
            try ("#!/bin/bash\n" + script + "\n").write(to: direnv, atomically: true, encoding: .utf8)
            try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: direnv.path)
        }
        let config = root.appendingPathComponent("DevelopmentEnvironment.plist")
        let data = try PropertyListSerialization.data(fromPropertyList: ["ProjectDirectory": root.path, "DirenvExecutable": direnv.path], format: .xml, options: 0)
        try data.write(to: config)
        return DevelopmentEnvironment.overlay(configuration: config, base: ["XAI_API_KEY": "stale-inherited"])
    }

    private let empty = Dictionary(uniqueKeysWithValues: DevelopmentEnvironment.managedKeys.map { ($0, "") })
        .merging(["SONORI_DEVELOPMENT_CREDENTIALS": "1"]) { $1 }

    func testOtherProvidersPreferEnvironmentThenKeychain() throws {
        let result = try overlay(direnv: #"printf '{"GEMINI_API_KEY":"stub-g","MINIMAX_API_KEY":""}'"#)
        XCTAssertEqual(result["GEMINI_API_KEY"], "stub-g")
        XCTAssertEqual(result["MINIMAX_API_KEY"], "")
    }

    func testLoadsOnlyWhitelistedKeyFromDirenv() throws {
        let result = try overlay(direnv: #"[[ -z ${XAI_API_KEY:-} ]] || exit 9; printf '{"XAI_API_KEY":"stub-fresh","OTHER":"x"}'"#)
        XCTAssertEqual(result, empty.merging(["XAI_API_KEY": "stub-fresh"]) { $1 })
    }

    func testLockedOrMissingNeverFallsBackToInherited() throws {
        for script in ["exit 1", "printf '{}'", nil] as [String?] {
            XCTAssertEqual(try overlay(direnv: script), empty)
        }
    }

    func testNormalBundleHasNoOverlay() {
        XCTAssertEqual(DevelopmentEnvironment.overlay(configuration: nil), [:])
    }
}
