import AppKit
import Foundation
import SonoriMacOS

@MainActor
private func runSonoriMain() {
    SonoriProcessLifecycle.installEarlySignalTrap()
    let config = SonoriLaunchConfig()

    let cliJson: String
    do {
        cliJson = try config.toCliJsonString()
    } catch {
        fputs("sonori launch config encoding failed: \(error)\n", stderr)
        exit(1)
    }

    let bridge: SonoriBridge
    do {
        bridge = try SonoriBridge(cliJson: cliJson)
    } catch {
        fputs("sonori runtime bootstrap failed: \(error)\n", stderr)
        exit(1)
    }

    let policy = bridge.snapshot.launchPolicy
    if policy.versionJsonOnly {
        defer { bridge.shutdown() }
        let versionJson = bridge.versionSnapshotJson()
        FileHandle.standardOutput.write(Data((versionJson + "\n").utf8))
        exit(0)
    }

    if !policy.shouldRunResidentLoop {
        bridge.shutdown()
        exit(0)
    }

    let app = NSApplication.shared
    let delegate = AppDelegate(bridge: bridge)
    app.delegate = delegate

    let lifecycle = SonoriProcessLifecycle(bridge: bridge)
    lifecycle.start()

    withExtendedLifetime((delegate, lifecycle)) {
        app.run()
    }
    bridge.shutdown()
}

MainActor.assumeIsolated {
    runSonoriMain()
}
