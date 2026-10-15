import XCTest
@testable import SonoriApp

@MainActor final class VerificationRuntimeTests: XCTestCase {
    func testEveryExistingVerificationFlagStaysIsolated() {
        for flag in ["--ui-smoke-test", "--installation-check", "--grok-audio-smoke",
                     "--edge-audio-smoke", "--korean-audio-smoke", "--listen-samples", "--live-chain-acceptance"] {
            XCTAssertTrue(VerificationRuntime.isIsolated(["Sonori", flag]), flag)
        }
        XCTAssertFalse(VerificationRuntime.isIsolated(["Sonori"]))
        XCTAssertFalse(VerificationRuntime.isIsolated(["Sonori", "--data-directory", "/tmp/caller-data"]))
    }
}
