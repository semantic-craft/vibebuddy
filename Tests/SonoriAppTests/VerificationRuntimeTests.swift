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

    /// QA copies must quit themselves: a forgotten `--ui-smoke-test` window ends at its limit,
    /// and any isolated run ends when its launcher is gone (launchd adopts it).
    func testIsolatedRunEndsAtItsLimitOrWithItsLauncher() {
        let window = IsolatedLifetime(arguments: ["Sonori", "--ui-smoke-test", "--lineup-preview"], launcher: 4242)
        XCTAssertEqual(window.limit, IsolatedLifetime.defaultLimit)
        XCTAssertFalse(window.isOver(elapsed: 60, parent: 4242))
        XCTAssertTrue(window.isOver(elapsed: IsolatedLifetime.defaultLimit, parent: 4242), "time limit")
        XCTAssertTrue(window.isOver(elapsed: 60, parent: 1), "launcher exited")
        let short = IsolatedLifetime(arguments: ["Sonori", "--ui-smoke-test", IsolatedLifetime.flag, "90"], launcher: 4242)
        XCTAssertTrue(short.isOver(elapsed: 90, parent: 4242))
        let audio = IsolatedLifetime(arguments: ["Sonori", "--edge-audio-smoke"], launcher: 4242)
        XCTAssertNil(audio.limit, "runs that finish by themselves get no time limit")
        XCTAssertFalse(audio.isOver(elapsed: 86_400, parent: 4242))
    }
}
