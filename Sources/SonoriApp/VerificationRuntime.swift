import Foundation
import SonoriCore

@MainActor enum VerificationRuntime {
    static func isIsolated(_ arguments: [String]) -> Bool {
        !Set(arguments).isDisjoint(with: [
            "--ui-smoke-test", "--installation-check", "--grok-audio-smoke",
            "--edge-audio-smoke", "--korean-audio-smoke", ListenSamples.flag, LiveChainAcceptance.flag
        ])
    }
    static let isolated = isIsolated(ProcessInfo.processInfo.arguments)
    /// `swift test` loads the app module into xctest, a binary the user's keychain ACL
    /// never lists, so any default credential store that reaches SecItem raises the
    /// "xctest wants to use your confidential information" prompt on every run. Test
    /// processes therefore get in-memory stores unless a test injects its own.
    static let isTestHost = isTestHost(processName: ProcessInfo.processInfo.processName,
                                       environment: ProcessInfo.processInfo.environment)
    /// `swift test` names its host `xctest` and sets no XCTest environment; Xcode sets
    /// `XCTestConfigurationFilePath`. Either marks a test process.
    nonisolated static func isTestHost(processName: String, environment: [String: String]) -> Bool {
        processName == "xctest" || environment["XCTestConfigurationFilePath"] != nil
            || environment["XCTestBundlePath"] != nil
    }
    static let session: Result<VerificationSession?, Error> = Result {
        isolated ? try VerificationSession() : nil
    }
    static var defaults: UserDefaults {
        if case .success(let value?) = session { return value.defaults }
        // A failed isolated setup must never write the installed app's defaults.
        return isolated ? fallback : .standard
    }
    private static let fallbackDomain = "SonoriUISmoke-" + UUID().uuidString
    private static let fallback = VerificationDefaults(suiteName: fallbackDomain)!
    static func cleanup() throws {
        guard isolated else { return }
        switch session {
        case .success(let value): try value?.cleanup()
        case .failure(let error):
            fallback.removePersistentDomain(forName: fallbackDomain)
            fallback.synchronize()
            throw error
        }
    }
}

/// An isolated QA process ends on its own instead of relying on whoever launched it to quit it:
/// a `--ui-smoke-test` window lives at most `--qa-lifetime-seconds` (default 30 minutes), and any
/// isolated run ends once the launcher that started it is gone. Two forgotten QA copies once sat
/// in the menu bar and Dock beside the daily App for hours (2026-10-19).
struct IsolatedLifetime: Equatable {
    static let flag = "--qa-lifetime-seconds"
    static let defaultLimit: TimeInterval = 30 * 60
    /// nil: no time limit (isolated runs other than the UI smoke window end by themselves).
    let limit: TimeInterval?
    let launcher: pid_t
    init(arguments: [String], launcher: pid_t) {
        self.launcher = launcher
        if let index = arguments.firstIndex(of: Self.flag), index + 1 < arguments.count, let seconds = TimeInterval(arguments[index + 1]), seconds > 0 {
            limit = seconds
        } else {
            limit = arguments.contains("--ui-smoke-test") ? Self.defaultLimit : nil
        }
    }
    /// The launcher check compares parents: a launcher that exits re-parents us to launchd.
    func isOver(elapsed: TimeInterval, parent: pid_t) -> Bool {
        parent != launcher || limit.map { elapsed >= $0 } ?? false
    }
}
