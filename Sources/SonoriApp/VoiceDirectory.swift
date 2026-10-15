import AVFoundation
import AppKit
import Combine
import SonoriCore

/// One application-wide directory. Presentation/filtering remains in LineupCatalog;
/// provider networking and runtime speech-language resolution remain with their owners.
@MainActor final class VoiceDirectory: ObservableObject {
    struct SystemVoice {
        let binding: LineupVoice
        var isFemale = false
    }
    struct Snapshot {
        let systemVoices: [LineupVoice]
        let entries: [LineupCatalog.Entry]
        let presets: [(String, [LineupVoice])]
    }
    static let shared = VoiceDirectory()
    private let enumerate: @MainActor () -> [SystemVoice]
    private var cached: Snapshot?
    private var observations = Set<AnyCancellable>()

    init(notifications: NotificationCenter = .default, enumerate: @escaping @MainActor () -> [SystemVoice] = VoiceDirectory.nativeVoices) {
        self.enumerate = enumerate
        // Opening/re-rendering a page reads the same snapshot. Native directory changes
        // and returning to the app invalidate it, even when every picker is closed.
        for event in [AVSpeechSynthesizer.availableVoicesDidChangeNotification, NSApplication.didBecomeActiveNotification] {
            notifications.publisher(for: event).receive(on: RunLoop.main).sink { [weak self] _ in
                self?.invalidate()
            }.store(in: &observations)
        }
    }
    var snapshot: Snapshot {
        if let cached { return cached }
        let value = makeSnapshot()
        cached = value
        return value
    }
    func ensureAvailable(_ voices: [LineupVoice]) throws {
        guard voices.contains(where: { $0.provider == "system" }) else { return }
        invalidate()
        let installed = Set(snapshot.systemVoices.map(\.voiceID))
        guard voices.filter({ $0.provider == "system" }).allSatisfy({ installed.contains($0.voiceID) }) else {
            throw LineupFailure.unavailableVoice
        }
    }
    /// Lazy invalidation lets all observing pages share the next enumeration.
    func invalidate() {
        objectWillChange.send()
        cached = nil
    }
    private func makeSnapshot() -> Snapshot {
        let system = enumerate()
        let entries = LineupCatalog.makeEntries(systemVoices: system.map(\.binding))
        let japaneseWomen = Set(system.filter { $0.isFemale && $0.binding.language.hasPrefix("ja") }.map { $0.binding.voiceID })
        return Snapshot(systemVoices: system.map(\.binding), entries: entries, presets: [
            ("中文系统组", entries.filter { $0.previewable && $0.binding.language.hasPrefix("zh") }.map(\.binding)),
            ("日语女声组（系统）", entries.filter { $0.previewable && japaneseWomen.contains($0.binding.voiceID) }.map(\.binding)),
            ("英文系统组", entries.filter { $0.previewable && $0.binding.language.hasPrefix("en") }.map(\.binding)),
            ("无需密钥基础包", entries.filter { $0.binding.provider == "edgeTTS" }.map(\.binding))
        ])
    }
    private static func nativeVoices() -> [SystemVoice] {
        AVSpeechSynthesisVoice.speechVoices().sorted { ($0.language, $0.name) < ($1.language, $1.name) }.map {
            SystemVoice(binding: LineupVoice(provider: "system", voiceID: $0.identifier, name: $0.name, language: $0.language), isFemale: $0.gender == .female)
        }
    }
}
