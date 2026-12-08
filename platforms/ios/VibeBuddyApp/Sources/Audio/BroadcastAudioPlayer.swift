import AVFoundation
import Foundation
import MediaPlayer
import Observation

public enum PlaybackSpeed: Float, CaseIterable, Identifiable, Sendable {
    case normal = 1.0
    case brisk = 1.25
    case fast = 1.5

    public var id: Float { rawValue }

    public var label: String {
        switch self {
        case .normal: return "1.0x"
        case .brisk: return "1.25x"
        case .fast: return "1.5x"
        }
    }

    public var next: PlaybackSpeed {
        switch self {
        case .normal: return .brisk
        case .brisk: return .fast
        case .fast: return .normal
        }
    }
}

public enum PlaybackBackend: Equatable, Sendable {
    case idle
    case m4aAudio
    case systemSpeech
}

@MainActor
@Observable
public final class BroadcastAudioPlayer: NSObject {
    public private(set) var currentItem: BroadcastItem?
    public private(set) var isPlaying = false
    public private(set) var currentTime: TimeInterval = 0
    public private(set) var duration: TimeInterval = 0
    public private(set) var activeBackend: PlaybackBackend = .idle
    public private(set) var lastError: String?

    public var playbackSpeed: PlaybackSpeed = .normal {
        didSet {
            applyPlaybackSpeed()
            updateNowPlayingInfo()
        }
    }

    public var onRequestNext: (() -> BroadcastItem?)?
    public var onRequestPrevious: (() -> BroadcastItem?)?
    public var onAutoAdvanceNext: (() -> BroadcastItem?)?
    public var onDidFinishItem: ((BroadcastItem) -> Void)?

    private var audioPlayer: AVAudioPlayer?
    private let speechSynthesizer = AVSpeechSynthesizer()
    private var progressTimer: Timer?
    private var remoteCommandsConfigured = false
    private let bundle: Bundle

    public init(bundle: Bundle = .main) {
        self.bundle = bundle
        super.init()
        speechSynthesizer.delegate = self
        configureRemoteCommands()
    }

    nonisolated public static func demoAudioURL(named name: String, in bundle: Bundle = .main) -> URL? {
        if let url = bundle.url(forResource: name, withExtension: "m4a", subdirectory: "DemoAudio") {
            return url
        }
        return bundle.url(forResource: name, withExtension: "m4a")
    }

    public func play(_ item: BroadcastItem) {
        stopInternal(clearCurrentItem: false)
        currentItem = item
        lastError = nil

        configureAudioSession()

        if let player = buildAVAudioPlayer(for: item) {
            audioPlayer = player
            player.delegate = self
            player.enableRate = true
            player.rate = playbackSpeed.rawValue
            player.prepareToPlay()
            duration = player.duration
            currentTime = 0

            if player.play() {
                activeBackend = .m4aAudio
                isPlaying = true
                startProgressTimer()
                updateNowPlayingInfo()
                return
            }
        }

        speakFallback(item)
    }

    public func togglePlayPause(fallbackItem: BroadcastItem? = nil) {
        if isPlaying {
            pause()
            return
        }
        if let audioPlayer {
            configureAudioSession()
            audioPlayer.rate = playbackSpeed.rawValue
            if audioPlayer.play() {
                isPlaying = true
                startProgressTimer()
                updateNowPlayingInfo()
            }
            return
        }
        if speechSynthesizer.isPaused {
            configureAudioSession()
            speechSynthesizer.continueSpeaking()
            isPlaying = true
            updateNowPlayingInfo()
            return
        }
        if let target = currentItem ?? fallbackItem {
            play(target)
        }
    }

    public func pause() {
        switch activeBackend {
        case .m4aAudio:
            audioPlayer?.pause()
        case .systemSpeech:
            speechSynthesizer.pauseSpeaking(at: .word)
        case .idle:
            break
        }
        isPlaying = false
        stopProgressTimer()
        updateNowPlayingInfo()
    }

    public func stop() {
        stopInternal(clearCurrentItem: true)
        deactivateAudioSession()
    }

    public func seek(to time: TimeInterval) {
        guard let audioPlayer, activeBackend == .m4aAudio else { return }
        let clamped = max(0, min(time, audioPlayer.duration))
        audioPlayer.currentTime = clamped
        currentTime = clamped
        updateNowPlayingInfo()
    }

    public func cycleSpeed() {
        playbackSpeed = playbackSpeed.next
    }

    public func playNext() {
        if let next = onRequestNext?() {
            play(next)
        }
    }

    public func playPrevious() {
        if let audioPlayer, activeBackend == .m4aAudio, audioPlayer.currentTime > 3 {
            seek(to: 0)
            return
        }
        if let previous = onRequestPrevious?() {
            play(previous)
        }
    }

    private func buildAVAudioPlayer(for item: BroadcastItem) -> AVAudioPlayer? {
        do {
            switch item.audioSource {
            case .bundledResource(let name):
                guard let url = Self.demoAudioURL(named: name, in: bundle) else {
                    return nil
                }
                return try AVAudioPlayer(contentsOf: url)
            case .cachedFile(let url):
                guard FileManager.default.fileExists(atPath: url.path) else {
                    return nil
                }
                return try AVAudioPlayer(contentsOf: url)
            case .inlineData(let data):
                guard !data.isEmpty else { return nil }
                return try AVAudioPlayer(data: data)
            case .none:
                return nil
            }
        } catch {
            lastError = error.localizedDescription
            return nil
        }
    }

    private func speakFallback(_ item: BroadcastItem) {
        let script = item.spokenScript.trimmingCharacters(in: .whitespacesAndNewlines)
        let text = script.isEmpty ? item.headline : script
        let utterance = AVSpeechUtterance(string: text)
        utterance.voice = AVSpeechSynthesisVoice(language: Self.preferredSpeechLanguage(for: text))
        utterance.rate = Self.speechRate(for: playbackSpeed)
        activeBackend = .systemSpeech
        duration = max(3, Double(text.count) / 14.0)
        currentTime = 0
        isPlaying = true
        speechSynthesizer.speak(utterance)
        updateNowPlayingInfo()
    }

    private func stopInternal(clearCurrentItem: Bool) {
        stopProgressTimer()
        audioPlayer?.delegate = nil
        audioPlayer?.stop()
        audioPlayer = nil
        if speechSynthesizer.isSpeaking || speechSynthesizer.isPaused {
            speechSynthesizer.stopSpeaking(at: .immediate)
        }
        isPlaying = false
        activeBackend = .idle
        currentTime = 0
        duration = 0
        if clearCurrentItem {
            currentItem = nil
            MPNowPlayingInfoCenter.default().nowPlayingInfo = nil
        }
    }

    private func applyPlaybackSpeed() {
        if let audioPlayer, activeBackend == .m4aAudio {
            audioPlayer.enableRate = true
            audioPlayer.rate = playbackSpeed.rawValue
        }
    }

    private func configureAudioSession() {
        let session = AVAudioSession.sharedInstance()
        do {
            try session.setCategory(
                .playback,
                mode: .spokenAudio,
                options: [.allowAirPlay, .allowBluetoothA2DP]
            )
            try session.setActive(true)
        } catch {
            lastError = error.localizedDescription
        }
    }

    private func deactivateAudioSession() {
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    }

    private func startProgressTimer() {
        stopProgressTimer()
        progressTimer = Timer.scheduledTimer(withTimeInterval: 0.25, repeats: true) { [weak self] _ in
            Task { @MainActor [weak self] in
                guard let self, let player = self.audioPlayer else { return }
                self.currentTime = player.currentTime
                self.duration = player.duration
            }
        }
    }

    private func stopProgressTimer() {
        progressTimer?.invalidate()
        progressTimer = nil
    }

    private func configureRemoteCommands() {
        guard !remoteCommandsConfigured else { return }
        remoteCommandsConfigured = true
        let center = MPRemoteCommandCenter.shared()

        center.playCommand.isEnabled = true
        center.playCommand.addTarget { [weak self] _ in
            Task { @MainActor [weak self] in
                self?.togglePlayPause()
            }
            return .success
        }

        center.pauseCommand.isEnabled = true
        center.pauseCommand.addTarget { [weak self] _ in
            Task { @MainActor [weak self] in
                self?.pause()
            }
            return .success
        }

        center.togglePlayPauseCommand.isEnabled = true
        center.togglePlayPauseCommand.addTarget { [weak self] _ in
            Task { @MainActor [weak self] in
                self?.togglePlayPause()
            }
            return .success
        }

        center.nextTrackCommand.isEnabled = true
        center.nextTrackCommand.addTarget { [weak self] _ in
            Task { @MainActor [weak self] in
                self?.playNext()
            }
            return .success
        }

        center.previousTrackCommand.isEnabled = true
        center.previousTrackCommand.addTarget { [weak self] _ in
            Task { @MainActor [weak self] in
                self?.playPrevious()
            }
            return .success
        }

        center.changePlaybackRateCommand.isEnabled = true
        center.changePlaybackRateCommand.supportedPlaybackRates = PlaybackSpeed.allCases.map {
            NSNumber(value: $0.rawValue)
        }
        center.changePlaybackRateCommand.addTarget { [weak self] event in
            guard let rateEvent = event as? MPChangePlaybackRateCommandEvent else {
                return .commandFailed
            }
            let target = PlaybackSpeed.allCases.min {
                abs($0.rawValue - rateEvent.playbackRate) < abs($1.rawValue - rateEvent.playbackRate)
            } ?? .normal
            Task { @MainActor [weak self] in
                self?.playbackSpeed = target
            }
            return .success
        }
    }

    private func updateNowPlayingInfo() {
        guard let item = currentItem else {
            MPNowPlayingInfoCenter.default().nowPlayingInfo = nil
            return
        }
        var info: [String: Any] = [
            MPMediaItemPropertyTitle: item.headline,
            MPMediaItemPropertyArtist: "\(item.platformName) · \(item.speakerLabel)",
            MPMediaItemPropertyAlbumTitle: "VibeBuddy",
            MPNowPlayingInfoPropertyPlaybackRate: isPlaying ? Double(playbackSpeed.rawValue) : 0.0,
            MPNowPlayingInfoPropertyDefaultPlaybackRate: Double(playbackSpeed.rawValue),
            MPNowPlayingInfoPropertyElapsedPlaybackTime: currentTime
        ]
        if duration > 0 {
            info[MPMediaItemPropertyPlaybackDuration] = duration
        }
        MPNowPlayingInfoCenter.default().nowPlayingInfo = info
    }

    private func handleItemCompletion() {
        stopProgressTimer()
        isPlaying = false
        activeBackend = .idle
        let finished = currentItem
        updateNowPlayingInfo()

        if let finished {
            onDidFinishItem?(finished)
        }
        if let next = onAutoAdvanceNext?() {
            play(next)
        } else {
            deactivateAudioSession()
        }
    }

    nonisolated public static func preferredSpeechLanguage(for text: String) -> String {
        for scalar in text.unicodeScalars {
            if (0x4E00...0x9FFF).contains(scalar.value) {
                return "zh-CN"
            }
        }
        return "en-US"
    }

    private static func speechRate(for speed: PlaybackSpeed) -> Float {
        switch speed {
        case .normal: return AVSpeechUtteranceDefaultSpeechRate
        case .brisk: return min(AVSpeechUtteranceMaximumSpeechRate, AVSpeechUtteranceDefaultSpeechRate * 1.15)
        case .fast: return min(AVSpeechUtteranceMaximumSpeechRate, AVSpeechUtteranceDefaultSpeechRate * 1.28)
        }
    }
}

extension BroadcastAudioPlayer: AVAudioPlayerDelegate {
    nonisolated public func audioPlayerDidFinishPlaying(_ player: AVAudioPlayer, successfully flag: Bool) {
        Task { @MainActor [weak self] in
            self?.handleItemCompletion()
        }
    }
}

extension BroadcastAudioPlayer: AVSpeechSynthesizerDelegate {
    nonisolated public func speechSynthesizer(
        _ synthesizer: AVSpeechSynthesizer,
        didFinish utterance: AVSpeechUtterance
    ) {
        Task { @MainActor [weak self] in
            self?.handleItemCompletion()
        }
    }
}
