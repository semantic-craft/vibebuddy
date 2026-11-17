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
    private let requestsVersionJson: Bool

    public init(arguments: [String] = Array(CommandLine.arguments.dropFirst())) {
        self.rawArgs = arguments
        self.requestsVersionJson = arguments.contains("--version-json")
    }

    public func toCliJsonString() throws -> String {
        var effectiveArgs = rawArgs
        if requestsVersionJson && !effectiveArgs.contains("--hook-preview") && !effectiveArgs.contains("--ui-smoke-test") {
            effectiveArgs.append("--hook-preview")
        }
        let payload: [String: Any] = ["args": effectiveArgs]
        let data = try JSONSerialization.data(withJSONObject: payload, options: [.sortedKeys])
        return String(decoding: data, as: UTF8.self)
    }
}

private final class SignalMonitor: @unchecked Sendable {
    static let shared = SignalMonitor()

    private let lock = NSLock()
    private var terminationRequested = false
    private var sources: [DispatchSourceSignal] = []
    private var onTermination: (@MainActor @Sendable () -> Void)?

    var isTerminationRequested: Bool {
        lock.lock()
        defer { lock.unlock() }
        return terminationRequested
    }

    func install() {
        lock.lock()
        terminationRequested = false
        guard sources.isEmpty else {
            lock.unlock()
            return
        }
        signal(SIGTERM, SIG_IGN)
        signal(SIGINT, SIG_IGN)
        let term = DispatchSource.makeSignalSource(signal: SIGTERM, queue: .main)
        let intr = DispatchSource.makeSignalSource(signal: SIGINT, queue: .main)
        for src in [term, intr] {
            src.setEventHandler { [weak self] in
                self?.handleSignal()
            }
            src.resume()
        }
        sources = [term, intr]
        lock.unlock()
    }

    func setTerminationHandler(_ handler: (@MainActor @Sendable () -> Void)?) {
        lock.lock()
        onTermination = handler
        let alreadyRequested = terminationRequested
        lock.unlock()
        if alreadyRequested, let handler {
            Task { @MainActor in
                handler()
            }
        }
    }

    private func handleSignal() {
        lock.lock()
        terminationRequested = true
        let handler = onTermination
        lock.unlock()
        if let handler {
            Task { @MainActor in
                handler()
            }
        }
    }
}

private final class LifecycleTimerBag: @unchecked Sendable {
    private let lock = NSLock()
    private var qaLifetimeTimer: DispatchSourceTimer?
    private var orphanWatchdogTimer: DispatchSourceTimer?

    func set(qaLifetime: DispatchSourceTimer?, orphanWatchdog: DispatchSourceTimer?) {
        lock.lock()
        let prevQa = qaLifetimeTimer
        let prevWatchdog = orphanWatchdogTimer
        qaLifetimeTimer = qaLifetime
        orphanWatchdogTimer = orphanWatchdog
        lock.unlock()
        prevQa?.cancel()
        prevWatchdog?.cancel()
    }

    func cancelAll() {
        set(qaLifetime: nil, orphanWatchdog: nil)
    }

    deinit {
        cancelAll()
    }
}

@MainActor
public final class SonoriProcessLifecycle {
    private let bridge: SonoriBridge
    private let launchPolicy: LaunchPolicySnapshot
    private let parentPid: pid_t
    private let timers = LifecycleTimerBag()

    public static nonisolated func installEarlySignalTrap() {
        SignalMonitor.shared.install()
    }

    public static nonisolated var isTerminationRequested: Bool {
        SignalMonitor.shared.isTerminationRequested
    }

    public init(bridge: SonoriBridge) {
        self.bridge = bridge
        self.launchPolicy = bridge.snapshot.launchPolicy
        self.parentPid = getppid()
    }

    deinit {
        timers.cancelAll()
        SignalMonitor.shared.setTerminationHandler(nil)
    }

    public func start() {
        ProcessInfo.processInfo.disableSuddenTermination()
        SignalMonitor.shared.install()
        if Self.isTerminationRequested {
            shutdownAndExit(code: 0)
            return
        }
        SignalMonitor.shared.setTerminationHandler { [weak self] in
            self?.shutdownAndExit(code: 0)
        }

        var qaTimer: DispatchSourceTimer?
        if let holdSeconds = launchPolicy.holdDurationSeconds {
            let timer = DispatchSource.makeTimerSource(queue: .main)
            timer.schedule(deadline: .now() + Double(holdSeconds))
            timer.setEventHandler { [weak self] in self?.shutdownAndExit(code: 0) }
            timer.resume()
            qaTimer = timer
        }

        let watchdog = DispatchSource.makeTimerSource(queue: .main)
        watchdog.schedule(deadline: .now() + 1.0, repeating: 1.0)
        watchdog.setEventHandler { [weak self] in
            if let self, self.parentPid > 1, getppid() != self.parentPid {
                self.shutdownAndExit(code: 0)
            }
        }
        watchdog.resume()
        timers.set(qaLifetime: qaTimer, orphanWatchdog: watchdog)
    }

    public func stop() {
        SignalMonitor.shared.setTerminationHandler(nil)
        timers.cancelAll()
    }

    public func shutdownAndExit(code: Int32 = 0) {
        stop()
        bridge.shutdown()
        exit(code)
    }
}
