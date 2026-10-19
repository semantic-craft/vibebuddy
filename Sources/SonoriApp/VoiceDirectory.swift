import AVFoundation
import AppKit
import Combine
import SonoriCore

/// One application-wide directory. Presentation/filtering remains in LineupCatalog;
/// provider networking and runtime speech-language resolution remain with their owners.
@MainActor final class VoiceDirectory: ObservableObject {
    struct SystemVoice: Equatable, Sendable {
        let binding: LineupVoice
        var isFemale = false
    }
    struct Snapshot {
        let systemVoices: [LineupVoice]
        let entries: [LineupCatalog.Entry]
        let presets: [(String, [LineupVoice])]
    }
    static let shared = VoiceDirectory()
    private let enumerate: @Sendable () -> [SystemVoice]
    private var cached: Snapshot?
    private var cachedVoices: [SystemVoice] = []
    /// Bumped by every synchronous enumeration or invalidation, so a slower background
    /// refresh never replaces a newer directory.
    private var generation = 0
    private var refreshing = false
    private var observations = Set<AnyCancellable>()

    init(notifications: NotificationCenter = .default, enumerate: @escaping @Sendable () -> [SystemVoice] = VoiceDirectory.nativeVoices) {
        self.enumerate = enumerate
        // Opening/re-rendering a page reads the same snapshot. A native directory change
        // invalidates it; returning to the app re-checks it off the main thread, because
        // opening a window activates the app and used to rebuild the directory on its
        // first frame. Pages re-render only when the installed voices actually changed.
        notifications.publisher(for: AVSpeechSynthesizer.availableVoicesDidChangeNotification).receive(on: RunLoop.main).sink { [weak self] _ in
            self?.invalidate()
        }.store(in: &observations)
        notifications.publisher(for: NSApplication.didBecomeActiveNotification).receive(on: RunLoop.main).sink { [weak self] _ in
            self?.refreshInBackground()
        }.store(in: &observations)
    }
    var snapshot: Snapshot {
        if let cached { return cached }
        generation += 1
        let voices = enumerate()
        let value = makeSnapshot(voices)
        cached = value; cachedVoices = voices
        return value
    }
    /// No snapshot yet means nobody has read the directory: the first read enumerates.
    func refreshInBackground() {
        guard cached != nil, !refreshing else { return }
        refreshing = true
        let started = generation
        let enumerate = self.enumerate
        Task { [weak self] in
            let voices = await Task.detached(priority: .utility) { enumerate() }.value
            guard let self else { return }
            self.refreshing = false
            guard self.generation == started, self.cached != nil, voices != self.cachedVoices else { return }
            self.objectWillChange.send()
            self.cached = self.makeSnapshot(voices); self.cachedVoices = voices
        }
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
        cached = nil; generation += 1
    }
    private func makeSnapshot(_ system: [SystemVoice]) -> Snapshot {
        let entries = LineupCatalog.makeEntries(systemVoices: system.map(\.binding))
        let japaneseWomen = Set(system.filter { $0.isFemale && $0.binding.language.hasPrefix("ja") }.map { $0.binding.voiceID })
        return Snapshot(systemVoices: system.map(\.binding), entries: entries, presets: [
            ("中文系统组", entries.filter { $0.previewable && $0.binding.language.hasPrefix("zh") }.map(\.binding)),
            ("日语女声组（系统）", entries.filter { $0.previewable && japaneseWomen.contains($0.binding.voiceID) }.map(\.binding)),
            ("英文系统组", entries.filter { $0.previewable && $0.binding.language.hasPrefix("en") }.map(\.binding)),
            ("无需密钥基础包", entries.filter { $0.binding.provider == "edgeTTS" }.map(\.binding))
        ])
    }
    nonisolated private static func nativeVoices() -> [SystemVoice] {
        AVSpeechSynthesisVoice.speechVoices().sorted { ($0.language, $0.name) < ($1.language, $1.name) }.map {
            SystemVoice(binding: LineupVoice(provider: "system", voiceID: $0.identifier, name: $0.name, language: $0.language), isFemale: $0.gender == .female)
        }
    }
}
