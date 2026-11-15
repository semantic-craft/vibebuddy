import AppKit
import Darwin

@MainActor
public protocol ActivationPolicySink {
    @discardableResult
    func setActivationPolicy(_ policy: NSApplication.ActivationPolicy) -> Bool
}

@MainActor
public final class SystemActivationPolicySink: ActivationPolicySink {
    public init() {}
    @discardableResult
    public func setActivationPolicy(_ policy: NSApplication.ActivationPolicy) -> Bool {
        NSApplication.shared.setActivationPolicy(policy)
    }
}

@MainActor
public final class RecordingActivationPolicySink: ActivationPolicySink {
    public private(set) var appliedPolicies: [NSApplication.ActivationPolicy] = []
    public init() {}
    @discardableResult
    public func setActivationPolicy(_ policy: NSApplication.ActivationPolicy) -> Bool {
        appliedPolicies.append(policy)
        return true
    }
    public var currentPolicy: NSApplication.ActivationPolicy? { appliedPolicies.last }
}

public struct SonoriLaunchConfig: Equatable, Sendable {
    public let rawArgs: [String]
    public let versionJsonOnly: Bool
    public let uiSmokeTest: Bool
    public let isPreview: Bool
    public let qaLifetimeSeconds: UInt64?

    public init(
        arguments: [String] = Array(CommandLine.arguments.dropFirst())
    ) {
        self.rawArgs = arguments
        self.versionJsonOnly = arguments.contains("--version-json")
        self.uiSmokeTest = arguments.contains("--ui-smoke-test")
        self.isPreview = arguments.contains("--lineup-preview")
            || arguments.contains("--onboarding-preview")
            || arguments.contains("--hook-preview")

        var parsedLifetime: UInt64?
        var idx = 0
        while idx < arguments.count {
            let arg = arguments[idx]
            if arg == "--qa-lifetime-seconds", idx + 1 < arguments.count {
                parsedLifetime = UInt64(arguments[idx + 1])
                idx += 1
            } else if let raw = arg.split(separator: "=", maxSplits: 1).last,
                      arg.hasPrefix("--qa-lifetime-seconds=") {
                parsedLifetime = UInt64(raw)
            }
            idx += 1
        }
        self.qaLifetimeSeconds = parsedLifetime
    }

    public var holdDurationSeconds: UInt64? {
        if let secs = qaLifetimeSeconds {
            return secs == 0 ? nil : secs
        }
        return isPreview ? 1800 : nil
    }

    public var shouldRunResidentLoop: Bool {
        if versionJsonOnly { return false }
        if uiSmokeTest { return holdDurationSeconds != nil }
        return true
    }

    public var effectiveExitDelaySeconds: Double? {
        guard let nominal = holdDurationSeconds else { return nil }
        return Double(nominal)
    }

    public func toCliJsonString() throws -> String {
        var effectiveArgs = rawArgs
        if versionJsonOnly && !effectiveArgs.contains("--hook-preview") && !effectiveArgs.contains("--ui-smoke-test") {
            effectiveArgs.append("--hook-preview")
        }
        let payload: [String: Any] = ["args": effectiveArgs]
        let data = try JSONSerialization.data(withJSONObject: payload, options: [.sortedKeys])
        return String(decoding: data, as: UTF8.self)
    }
}

private nonisolated(unsafe) var sonoriTerminationFlag: sig_atomic_t = 0

private func sonoriSignalTrap(_ signalNumber: Int32) {
    sonoriTerminationFlag = signalNumber
}

@MainActor
public final class SonoriProcessLifecycle {
    private let config: SonoriLaunchConfig
    private let bridge: SonoriBridge
    private let parentPid: pid_t
    private var signalPollTimer: DispatchSourceTimer?
    private var qaLifetimeTimer: DispatchSourceTimer?
    private var orphanWatchdogTimer: DispatchSourceTimer?

    public static nonisolated func installEarlySignalTrap() {
        sonoriTerminationFlag = 0
        signal(SIGTERM, sonoriSignalTrap)
        signal(SIGINT, sonoriSignalTrap)
    }

    public static nonisolated var isTerminationRequested: Bool {
        sonoriTerminationFlag != 0
    }

    public init(config: SonoriLaunchConfig, bridge: SonoriBridge) {
        self.config = config
        self.bridge = bridge
        self.parentPid = getppid()
    }

    public func start() {
        ProcessInfo.processInfo.disableSuddenTermination()
        if Self.isTerminationRequested {
            shutdownAndExit(code: 0)
        }

        let sigPoll = DispatchSource.makeTimerSource(queue: .main)
        sigPoll.schedule(deadline: .now() + 0.02, repeating: 0.02)
        sigPoll.setEventHandler { [weak self] in
            if Self.isTerminationRequested { self?.shutdownAndExit(code: 0) }
        }
        sigPoll.resume()
        signalPollTimer = sigPoll

        if let delay = config.effectiveExitDelaySeconds {
            let timer = DispatchSource.makeTimerSource(queue: .main)
            timer.schedule(deadline: .now() + delay)
            timer.setEventHandler { [weak self] in self?.shutdownAndExit(code: 0) }
            timer.resume()
            qaLifetimeTimer = timer
        }

        let watchdog = DispatchSource.makeTimerSource(queue: .main)
        watchdog.schedule(deadline: .now() + 1.0, repeating: 1.0)
        watchdog.setEventHandler { [weak self] in
            if let self, self.parentPid > 1, getppid() != self.parentPid { self.shutdownAndExit(code: 0) }
        }
        watchdog.resume()
        orphanWatchdogTimer = watchdog
    }

    public func stop() {
        signalPollTimer?.cancel(); signalPollTimer = nil
        qaLifetimeTimer?.cancel(); qaLifetimeTimer = nil
        orphanWatchdogTimer?.cancel(); orphanWatchdogTimer = nil
    }

    public func shutdownAndExit(code: Int32 = 0) {
        stop()
        bridge.shutdown()
        exit(code)
    }
}
