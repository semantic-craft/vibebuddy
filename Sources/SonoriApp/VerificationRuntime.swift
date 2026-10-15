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
