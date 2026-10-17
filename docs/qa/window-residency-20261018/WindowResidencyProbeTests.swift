import AppKit
import SwiftUI
import XCTest
import Darwin
import SonoriCore
@testable import SonoriApp

@MainActor final class WindowResidencyProbeTests: XCTestCase {
    private func footprint() throws -> UInt64 {
        var usage = rusage_info_v4()
        let status = withUnsafeMutablePointer(to: &usage) { pointer in
            pointer.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) {
                proc_pid_rusage(getpid(), RUSAGE_INFO_V4, $0)
            }
        }
        XCTAssertEqual(status, 0)
        return usage.ri_phys_footprint
    }

    func testFirstWindowsFitExistingGrowthBudget() async throws {
        _ = NSApplication.shared
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriWindowMemory-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let sources = ["codex", "cursor", "antigravity", "opencode", "yobiru", "zcode", "deepseek-harness"]
        let active = sources.map { AgentProfile(id: .platformSpeaker($0), name: $0, voice: store.defaultVoice) }
            + (0..<15).map { AgentProfile(id: AgentIdentity(source: "grok-bot-cache", accountScope: "fixture", stableAgentID: "bot-\($0)"), name: "Bot \($0)", voice: store.defaultVoice) }
        try store.update { snapshot in
            snapshot.paused = true
            snapshot.agents = ProcessInfo.processInfo.environment["SONORI_PROBE_MINIMAL"] == "1" ? Array(active.prefix(1)) : active
            snapshot.reports = (0..<2000).map { index in
                Report(nativeID: "fixture-\(index)", agent: active[index % active.count].id,
                       text: "Fixture report", occurredAt: .now)
            }
        }
        let model = AppModel(store: store, startMonitoring: false,
            voiceServices: VoiceServices(credentials: MemoryVoiceCredentials()), sourceRoots: SourceRoots(home: root))
        let baseline = try footprint()
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 1100, height: 800),
                              styleMask: [.titled, .closable, .resizable], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        defer { window.close() }
        let opening = ShellWindowOpeningCoordinator()
        opening.open(id: "fixture-lineup", prepare: {}, focusExisting: { false }, create: {
            window.contentView = NSHostingView(rootView: LineupWindow(model: model))
        }, activate: { window.orderFront(nil); window.contentView?.layoutSubtreeIfNeeded() })
        try await Task.sleep(for: .seconds(1))
        print("PHASE_LINEUP MiB=\(Double(try footprint()) / 1_048_576)")
        let settings = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 720, height: 650),
                                styleMask: [.titled, .closable], backing: .buffered, defer: false)
        settings.isReleasedWhenClosed = false
        defer { settings.close() }
        opening.open(id: "fixture-settings", prepare: {}, focusExisting: { false }, create: {
        settings.contentView = NSHostingView(rootView: ShellWindowContent { Form {
            VoiceProviderSettingsView(services: model.voiceServices, store: store)
            TextServiceEditor(model: model, store: store)
        }.formStyle(.grouped) })
        }, activate: { settings.orderFront(nil); settings.contentView?.layoutSubtreeIfNeeded() })
        try await Task.sleep(for: .seconds(1))
        // Measure while both first windows are constructed.
        try await Task.sleep(for: .seconds(1))
        let current = try footprint()
        let growth = current > baseline ? current - baseline : 0
        print("FIRST_WINDOWS_MEMORY baselineMiB=\(Double(baseline) / 1_048_576) footprintMiB=\(Double(current) / 1_048_576) growthMiB=\(Double(growth) / 1_048_576)")
        XCTAssertLessThanOrEqual(growth, HealthThresholds.standard.footprintGrowthPerHour,
                                "First shell windows must fit the existing 50 MiB growth budget")
    }
}
