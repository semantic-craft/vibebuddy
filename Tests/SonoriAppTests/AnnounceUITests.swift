import XCTest
import SonoriCore
@testable import SonoriApp

/// Milestone ③ UI: the timed mute, the platform sections and the persona file creation.
@MainActor final class AnnounceUITests: XCTestCase {
    private func store() throws -> (InboxStore, URL) {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriAnnounceUI-\(UUID())")
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        return (try InboxStore(url: root.appendingPathComponent("state.json")), root)
    }
    func testTimedMuteIsDoNotDisturbWithACountdownThatLiftsItself() async throws {
        let (store, root) = try store(); defer { try? FileManager.default.removeItem(at: root) }
        let model = AppModel(store: store, housekeeping: false, voiceServices: VoiceServices(credentials: MemoryVoiceCredentials()))
        let now = Date(timeIntervalSince1970: 1_000)
        model.muteTemporarily(for: 0.2, now: now)
        XCTAssertTrue(model.manualDoNotDisturb, "a timed mute is 勿扰")
        XCTAssertTrue(model.player.doNotDisturb)
        XCTAssertEqual(model.muteUntil, now.addingTimeInterval(0.2))
        XCTAssertEqual(MenuBarPanel.countdown(until: now.addingTimeInterval(898), now: now), "14:58")
        XCTAssertEqual(MenuBarPanel.countdown(until: now, now: now.addingTimeInterval(5)), "00:00", "never negative")
        let deadline = Date().addingTimeInterval(3)
        while model.manualDoNotDisturb && Date() < deadline { try await Task.sleep(for: .milliseconds(20)) }
        XCTAssertFalse(model.manualDoNotDisturb, "lifts itself")
        XCTAssertNil(model.muteUntil)
        model.muteTemporarily(for: 60, now: .now)
        model.manualDoNotDisturb = false
        XCTAssertNil(model.muteUntil, "turning 勿扰 off elsewhere ends the countdown")
        model.muteTemporarily(for: 60, now: .now)
        model.endTemporaryMute()
        XCTAssertFalse(model.manualDoNotDisturb); XCTAssertNil(model.muteUntil)
    }
    func testLineupSectionsFollowPlatformOrderAndSubtitleCountsMutedProjects() {
        let voice = AgentProfile.defaultSystemVoice
        let profiles = [
            AgentProfile(id: .platformSpeaker("deepseek-harness"), name: "DeepSeek Harness", voice: voice),
            AgentProfile(id: .projectSpeaker("codex", project: "p1"), name: "Codex · p1", voice: voice),
            AgentProfile(id: .projectSpeaker("claude-code", project: "p1"), name: "Claude Code · p1", voice: voice),
            AgentProfile(id: .projectSpeaker("codex", project: "p2"), name: "Codex · p2", voice: voice)
        ]
        let sections = LineupWall.platformSections(profiles)
        XCTAssertEqual(sections.map(\.source), ["claude-code", "codex", "deepseek-harness"])
        XCTAssertEqual(sections.map { $0.members.count }, [1, 2, 1])
        XCTAssertEqual(LineupWall.subtitle(count: 5, muted: 2, speaking: true), "5 个声音配置 · 2 个项目已静音 · 正在朗读")
        XCTAssertEqual(LineupWall.subtitle(count: 5, muted: 0, speaking: false), "5 个声音配置")
    }
    func testNewPersonaFileIsCopiedFromTheTemplateAndLoads() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriPersonaCreate-\(UUID())")
        defer { try? FileManager.default.removeItem(at: directory) }
        let library = PersonaLibrary()
        XCTAssertThrowsError(try library.createPersona(), "no folder, no file")
        library.configure(directory: directory)
        let first = try library.createPersona()
        XCTAssertEqual(first.lastPathComponent, "custom-1.md")
        XCTAssertEqual(library.catalog["custom-1"]?.name, "新人设")
        XCTAssertNotNil(library.catalog["custom-1"]?.openings[.chinese], "the template's sections come along")
        let second = try library.createPersona()
        XCTAssertEqual(second.lastPathComponent, "custom-2.md")
        XCTAssertEqual(library.catalog["custom-2"]?.name, "新人设 2")
        XCTAssertEqual(library.file(for: "custom-2"), second)
    }
}
