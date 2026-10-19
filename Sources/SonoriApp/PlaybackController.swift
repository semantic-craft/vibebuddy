import AVFoundation
import Combine
import NaturalLanguage
import SonoriCore
import SonoriAudio

@MainActor final class PlaybackController: NSObject, ObservableObject, AVSpeechSynthesizerDelegate {
    @Published private(set) var isSpeaking = false
    var onReportPlayback: ((SpeechJob) -> Void)?
    private let services: VoiceServices
    private let audioExecution: AudioExecution
    private let cloudQueue = CompletionSpeechQueue()
    private var cloudActive = false
    private var cloudGeneration = UUID()
    private var fallbackNote: String?
    private var announcedJobID: UUID?
    var doNotDisturb = false { didSet { updateAudioGate(); if !doNotDisturb { pump() } } }
    @Published private(set) var current: SpeechJob?
    @Published private(set) var status = "等待朗读"
    /// Lifecycle source for the menu panel, capsule and VoiceOver (#130).
    @Published private(set) var phase: PlaybackPhase = .idle
    private var phaseBeforePause: PlaybackPhase?
    /// User-visible notice when Sonori switched voices on its own (e.g. Edge TTS → system).
    @Published private(set) var fallbackNotice: String?
    private let store: InboxStore
    private let synthesizer: AVSpeechSynthesizer
    private var activeUtterance: ObjectIdentifier?
    private var remaining: [String] = []
    private var subscription: AnyCancellable?
    private var previewing = false
    private var previewPaused = false
    private var preparation: Task<Void, Never>?
    private let processText: @Sendable (String, ReadingSettings, TextServiceSettings, String?) async throws -> ProcessedText
    /// Rate-limit backoff seams (#133): delay before the single retry, the clock, and the tick sleeper.
    private let retryDelay: @MainActor () -> TimeInterval
    private let now: @MainActor () -> Date
    private let sleep: @Sendable (TimeInterval) async throws -> Void
    static let backoffTick: TimeInterval = 0.1
    /// Providers whose readings play piece by piece as they are synthesized. Experiment,
    /// off by default: `defaults write <bundle id> experimentalEdgeStreaming -bool YES`.
    private let streamingProviders: Set<String>
    static func experimentalStreamingProviders() -> Set<String> {
        ShellPreferences.runtimeDefaults.bool(forKey: "experimentalEdgeStreaming") ? ["edgeTTS"] : []
    }
    /// 2.5 s ± 20 % jitter: short enough that a report stays close to the agent's progress.
    static func defaultRetryDelay() -> TimeInterval { 2.5 * Double.random(in: 0.8...1.2) }

    init(store: InboxStore, synthesizer: AVSpeechSynthesizer = AVSpeechSynthesizer(),
         services: VoiceServices = VoiceServices(),
         makeAudioPlayer: @escaping (Data) throws -> any SpeechAudioPlayer = { data in
             try NativeSpeechAudioPlayer(data: data)
         }, processText: (@Sendable (String, ReadingSettings, TextServiceSettings, String?) async throws -> ProcessedText)? = nil,
         retryDelay: @escaping @MainActor () -> TimeInterval = PlaybackController.defaultRetryDelay,
         now: @escaping @MainActor () -> Date = Date.init,
         sleep: @escaping @Sendable (TimeInterval) async throws -> Void = { try await Task.sleep(for: .seconds($0)) },
         streamingProviders: Set<String> = PlaybackController.experimentalStreamingProviders()) {
        self.services = services; self.audioExecution = AudioExecution(makePlayer: makeAudioPlayer)
        self.streamingProviders = streamingProviders
        self.retryDelay = retryDelay; self.now = now; self.sleep = sleep
        self.synthesizer = synthesizer
        self.processText = processText ?? { text, reading, service, context in
            try await SummaryRouting.generate(service: service) { selected in
                // Stored key reads run on a worker queue with a timeout, so a hung
                // keychain prompt suspends this closure instead of holding the main
                // thread (#156); a lapsed budget surfaces as `keychainTimedOut`.
                let credentials = await TextServiceCredentials.shared
                let revision = await credentials.configurationRevision
                var key = try await credentials.read(selected.id, ifUnchangedSince: revision)
                if key == nil, selected.id == SummaryRouting.geminiCredentialID {
                    key = await services.storedKey(.gemini)
                }
                guard revision == (await credentials.configurationRevision) else { throw TextProcessingFailure.configuration }
                guard let key else { throw TextProcessingFailure.missingKey }
                return try await ReportTextService.shared.generate(text: text, reading: reading, service: selected, key: key, requirementContext: context)
            }
        }
        self.store = store
        if let voice = Self.defaultVoice { store.defaultVoice = voice }
        super.init()
        store.preferredNewSourceVoice = { [weak services] in
            if services?.available("gemini") == true {
                return VoiceProfile(voiceID: "Aoede", language: "ja-JP", provider: "gemini", model: GeminiSpeechSynthesizer.defaultModel)
            }
            if services?.available("grok") == true {
                return VoiceProfile(voiceID: "eve", language: "ja-JP", provider: "grok")
            }
            // A catalog default is not a connection claim; missing credentials still fail normally.
            return VoiceProfile(voiceID: "Aoede", language: "ja-JP", provider: "gemini", model: GeminiSpeechSynthesizer.defaultModel)
        }
        audioExecution.onSpeakingChanged = { [weak self] in self?.isSpeaking = $0 }
        audioExecution.onHeld = { [weak self] in self?.enter(.held) }
        synthesizer.delegate = self
        subscription = store.$snapshot.sink { [weak self] _ in
            Task { @MainActor [weak self] in self?.pump() }
        }
    }
    var isPreviewing: Bool { previewing }
    var pendingCount: Int { store.snapshot.queue.filter { $0.id != current?.id }.count }
    var isPaused: Bool { previewing ? previewPaused : store.snapshot.paused }
    var isPlatformPaused: Bool { cloudActive ? isPaused : synthesizer.isPaused }
    static var voices: [AVSpeechSynthesisVoice] { AVSpeechSynthesisVoice.speechVoices().sorted { ($0.language, $0.name) < ($1.language, $1.name) } }
    static var defaultVoice: VoiceProfile? {
        guard let voice = AVSpeechSynthesisVoice(language: "zh-CN") ?? voices.first else { return nil }
        return VoiceProfile(voiceID: voice.identifier, language: voice.language)
    }
    private var pendingFinish: (job: SpeechJob, state: PlaybackState, failure: String?)?
    /// Enter a lifecycle phase; its wording replaces any one-off notice.
    private func enter(_ next: PlaybackPhase) {
        phase = next
        if let text = next.statusText(now: now()) { status = text }
    }
    /// In-flight phases resume as they were; resting ones are recomputed from the queue.
    nonisolated static func resumedPhase(_ before: PlaybackPhase?, resting: PlaybackPhase) -> PlaybackPhase {
        switch before {
        case .none, .idle, .queued, .paused, .failed: resting
        case .some(let phase): phase
        }
    }
    private var restingPhase: PlaybackPhase {
        let queued = store.snapshot.queue.count
        if store.snapshot.paused, queued > 0 { return .paused }
        return queued == 0 ? .idle : .queued(count: queued)
    }
    /// With nothing in flight, the phase follows the queue without touching notices.
    /// A failure stays visible until the next report enters a lifecycle phase.
    private func settlePhase() {
        guard current == nil, !previewing, !cloudActive, activeUtterance == nil, preparation == nil else { return }
        if case .failed = phase { return }
        phase = restingPhase
    }
    private func updateAudioGate() {
        audioExecution.update(paused: isPaused, startBlocked: !previewing && doNotDisturb)
    }
    func pump() {
        updateAudioGate()
        if let pending = pendingFinish {
            do {
                try store.finish(pending.job, state: pending.state, failure: pending.failure)
                pendingFinish = nil
            } catch { status = "播放结果无法保存；磁盘恢复后可暂停／继续重试"; return }
        }
        settlePhase()
        // Scheduled quiet hours only suppress automatic receipt, as before M1;
        // explicitly queued history replays remain available.
        guard !doNotDisturb, !store.snapshot.paused else { return }
        if let job = current {
            guard !cloudActive, preparation == nil, let voice = AVSpeechSynthesisVoice(identifier: job.voice.voiceID) else { return }
            if activeUtterance == nil { speakNext(voice: voice, profile: job.voice) }
            else if announcedJobID == nil && synthesizer.isPaused { _ = synthesizer.continueSpeaking() }
            return
        }
        guard !previewing, var job = store.snapshot.queue.first else { return }
        job.voice = job.voice.binding(job.catalogVoice).forReading(job.reading?.language ?? .original)
        fallbackNote = nil; fallbackNotice = nil
        if job.tier == .cue {
            current = job; startChime(job); return
        }
        if job.voice.provider == "system" {
            guard let voice = AVSpeechSynthesisVoice(identifier: job.voice.voiceID), voice.language == job.voice.language else {
                finish(job, .failed, "指定系统声音缺失或语言不匹配；请重新选择音色。"); return
            }
        }
        let reading = job.reading ?? ReadingSettings()
        guard reading.language != .voice else {
            finish(job, .failed, "跟随音色仅支持中、日、韩、英；请明确选择原语言或更换朗读语言。"); return
        }
        guard reading.language.accepts(job.voice.language, provider: job.voice.provider) else {
            finish(job, .failed, "朗读语言与指定音色不兼容；请在声音设置选择兼容音色，未自动替换。"); return
        }
        current = job
        if job.preparedText != nil || (!reading.summary && reading.language == .original) {
            begin(job); return
        }
        enter(.preparing)
        preparation = Task { [weak self] in
            guard let self else { return }
            do {
                guard let service = job.textService else { throw TextProcessingFailure.configuration }
                var styled = reading
                styled.contentStyle = self.store.contentStyle.configuration
                styled.styleWording = Self.styleWording(for: job.voice, reading: reading)
                let result = try await self.processText(job.text, styled, service, job.requirementContext)
                try Task.checkCancellation()
                guard self.current?.id == job.id else { return }
                try self.store.prepared(job, result: result, text: result.text, failure: result.fallbackReason)
            } catch {
                guard !Task.isCancelled, self.current?.id == job.id else { return }
                let message = (error as? TextProcessingFailure)?.message ?? "文本处理失败；原文已保留。"
                // A requested translation must not be replaced by original text in the target voice.
                if reading.language != .original {
                    self.finish(job, .failed, message); return
                }
                do { try self.store.prepared(job, result: nil, text: job.text, failure: message + " 本次回退朗读原文。") }
                catch { self.finish(job, .failed, "文本处理结果无法保存。"); return }
            }
            guard let prepared = self.store.snapshot.queue.first(where: { $0.id == job.id }), self.current?.id == job.id else { return }
            self.preparation = nil
            self.begin(prepared)
        }
    }
    private func startChime(_ job: SpeechJob) {
        cloudActive = true
        let generation = UUID(); cloudGeneration = generation
        cloudQueue.enqueue(id: job.id.uuidString) { [weak self] in
            guard let self else { return }
            do {
                self.updateAudioGate()
                try await self.audioExecution.run(volume: job.voice.volume, generate: {
                    ChimeAudio.wave(job.chime ?? .bell)
                }, beforeStart: {
                    try self.store.started(job)
                }, onStart: {
                    self.announcedJobID = job.id
                    self.enter(.cue(label: (job.chime ?? .bell).label))
                    self.onReportPlayback?(job)
                })
                guard self.cloudGeneration == generation else { return }
                self.finish(job, .played)
            } catch {
                guard !Task.isCancelled, self.cloudGeneration == generation else { return }
                self.finish(job, .failed, "提示音播放失败；回报已保留。")
            }
        }
    }

    private func begin(_ queuedJob: SpeechJob) {
        var job = queuedJob; job.voice = job.voice.binding(job.catalogVoice).forReading(job.reading?.language ?? .original)
        let text = job.preparedText ?? job.text
        guard text.count <= 11800 else { finish(job, .failed, "朗读文本超过 11800 字符；原文已保留，未截断朗读。"); return }
        // Guard the final payload, including original-language and persisted prepared jobs.
        guard !job.voice.language.hasPrefix("ja") || NLLanguageRecognizer.dominantLanguage(for: text) == .japanese else {
            finish(job, .failed, "原文已保留；非日语文本不会发送给日语音色。"); return
        }
        let spoken = Self.spokenText(text, job: job)
        guard job.reading?.summary != true || spoken.count <= 900 else {
            finish(job, .failed, "摘要加来源前缀超过 900 字；原文已保留，未截断播报。"); return
        }
        current = job
        if job.voice.provider != "system" {
            startCloud(text: spoken, voice: job.voice, job: job)
            return
        }
        guard let voice = AVSpeechSynthesisVoice(identifier: job.voice.voiceID) else {
            finish(job, .failed, "指定系统声音不可用"); return
        }
        remaining = Self.chunks(spoken)
        speakNext(voice: voice, profile: job.voice)
    }
    static func spokenText(_ text: String, job: SpeechJob) -> String {
        let knownSources = ["codex", "cursor", "grok-build", "grok-bot-cache", "yobiru", "antigravity"]
        let source = job.source.flatMap { knownSources.contains($0) ? PlatformSpeakerNames.name($0) : nil }
        let origin = source.map { $0 == job.name ? job.name : "\(job.name)、\($0)" } ?? job.name
        if job.voice.language.hasPrefix("ja") { return "\(origin)から、\(text)との通知です。" }
        return "\(origin)。\(text)"
    }
    static func chunks(_ text: String) -> [String] {
        var result: [String] = []; var rest = text[...]
        while !rest.isEmpty {
            let end = rest.index(rest.startIndex, offsetBy: min(700, rest.count))
            result.append(String(rest[..<end])); rest = rest[end...]
        }
        return result
    }
    private func speakNext(voice: AVSpeechSynthesisVoice, profile: VoiceProfile) {
        guard !remaining.isEmpty else {
            if let job = current { finish(job, .played) }
            else { previewing = false; previewProfile = nil; fallbackNote = nil; status = "试听播放结束"; pump() }
            return
        }
        if isPaused { enter(.paused); return }
        if let job = current {
            if doNotDisturb && announcedJobID != job.id { enter(.held); return }
            if announcedJobID != job.id {
                // Preserve the inbox's existing write-before-speech failure boundary.
                do { try store.started(job, fallback: fallbackNote) }
                catch { current = nil; remaining = []; status = "无法保存播放状态，已停止"; phase = restingPhase; return }
            }
        }
        let utterance = AVSpeechUtterance(string: remaining.removeFirst())
        utterance.voice = voice; utterance.rate = profile.rate; utterance.volume = profile.volume
        activeUtterance = ObjectIdentifier(utterance)
        enter(.awaitingSystemVoice)
        synthesizer.speak(utterance)
    }
    private var previewProfile: VoiceProfile?
    static func voiceStyle(_ voice: VoiceProfile) -> VoiceStyle {
        guard let provider = VoiceProvider(rawValue: voice.provider), SpeechSynthesis.supportsStyle(provider) else { return .standard }
        return VoiceStyle(stored: voice.style)
    }
    static func voiceLanguage(_ code: String) -> VoiceLanguage? {
        VoiceLanguage.allCases.first { code.lowercased().hasPrefix($0.rawValue) }
    }
    /// Summary wording follows the spoken language: the target, or the voice's when reading the original language.
    static func styleWording(for voice: VoiceProfile, reading: ReadingSettings) -> String? {
        guard reading.summary else { return nil }
        let code = [.zh, .en, .ja, .ko].contains(reading.language) ? reading.language.rawValue : voice.language
        return voiceLanguage(code).flatMap { voiceStyle(voice).wording($0) }
    }
    static func styledPreview(_ voice: VoiceProfile) -> String? {
        voiceLanguage(voice.language).flatMap { voiceStyle(voice).previewLine($0) }
    }
    @discardableResult func preview(_ selected: AgentProfile) -> Bool {
        var profile = store.resolvedProfile(selected)
        let reading = profile.reading ?? store.inheritedReading(for: profile.id.source)
        profile.voice = profile.voice.binding(profile.catalogVoice).forReading(reading.language)
        guard current == nil, !previewing else { status = "请先停止当前播放再试听"; return false }
        previewing = true; previewPaused = false; previewProfile = profile.voice; fallbackNotice = nil
        var sample: String
        if profile.voice.language.hasPrefix("en") { sample = "This is a voice preview for \(profile.name). Receiving a report does not mean the task is complete." }
        else if profile.voice.language.hasPrefix("ja") { sample = "これは \(profile.name) の音声サンプルです。報告の受信はタスクの完了を意味しません。" }
        else if profile.voice.language.hasPrefix("ko") { sample = VoiceLanguage.korean.readAloudPreview }
        else { sample = "这是 \(profile.name) 的声音试听示例。收到回报不表示任务已经完成。" }
        // A neutral line cannot demonstrate a persona (VibeBuddy parity).
        if let styled = Self.styledPreview(profile.voice) { sample = styled }
        if profile.voice.provider != "system" {
            startCloud(text: sample, voice: profile.voice, job: nil); return true
        }
        guard let voice = AVSpeechSynthesisVoice(identifier: profile.voice.voiceID), voice.language == profile.voice.language else {
            previewing = false; status = "指定系统声音不可用"; return false
        }
        remaining = [sample]
        speakNext(voice: voice, profile: profile.voice)
        return true
    }
    func togglePause() {
        do {
            let pause = !isPaused
            try store.update { $0.paused = pause }
            if previewing { previewPaused = pause }
            updateAudioGate()
            if pause {
                isSpeaking = false; _ = synthesizer.pauseSpeaking(at: .immediate)
                if phase != .paused { phaseBeforePause = phase }
                enter(.paused)
            } else {
                status = "继续播放"
                // Resume where the lifecycle was; a later transition overrides this.
                phase = Self.resumedPhase(phaseBeforePause, resting: restingPhase)
                phaseBeforePause = nil
                if previewing || !doNotDisturb || announcedJobID != nil { _ = synthesizer.continueSpeaking() }
                if previewing, !cloudActive, activeUtterance == nil,
                   let profile = previewProfile, let voice = AVSpeechSynthesisVoice(identifier: profile.voiceID) {
                    speakNext(voice: voice, profile: profile)
                }
                pump()
            }
        } catch { status = "暂停状态保存失败" }
    }
    func skip() {
        let job = current
        cancelCloud()
        preparation?.cancel(); preparation = nil
        isSpeaking = false
        activeUtterance = nil; remaining = []; previewing = false; previewProfile = nil
        _ = synthesizer.stopSpeaking(at: .immediate)
        if let job { finish(job, .skipped) }
        else { fallbackNote = nil; status = "已停止试听"; pump() }
    }
    func cancelTextPreparation() {
        guard preparation != nil, let job = current else { return }
        preparation?.cancel(); preparation = nil
        finish(job, .failed, "文本服务已关闭，当前处理已取消；原文保留。")
    }
    func stopAll() {
        do { try store.update { $0.paused = true }; try store.removePending(except: current?.id); skip() }
        catch { status = "停止状态保存失败" }
    }
    private func finish(_ job: SpeechJob, _ state: PlaybackState, _ failure: String? = nil, reason: PlaybackFailureReason = .other) {
        cancelCloud()
        fallbackNote = nil
        preparation?.cancel(); preparation = nil
        isSpeaking = false
        current = nil; announcedJobID = nil; activeUtterance = nil; remaining = []
        phaseBeforePause = nil
        phase = state == .failed ? .failed(provider: job.voice.provider, reason: reason) : restingPhase
        do {
            try store.finish(job, state: state, failure: failure)
            status = failure ?? (state == .played ? "播放结束" : "已跳过")
            pump()
        } catch {
            pendingFinish = (job, state, failure)
            status = "播放结果无法保存；磁盘恢复后可暂停／继续重试"
        }
    }
    private func cancelCloud() {
        cloudGeneration = UUID(); cloudQueue.cancel()
        audioExecution.cancel(); cloudActive = false
    }
    private struct PlaybackPersistenceFailure: Error {}
    private func startCloud(text: String, voice: VoiceProfile, job: SpeechJob?) {
        cloudActive = true
        let generation = UUID(); cloudGeneration = generation
        cloudQueue.enqueue(id: job?.id.uuidString ?? generation.uuidString) { [weak self] in
            guard let self else { return }
            var candidates = [voice]
            if voice.allowsFallback, voice.provider != "edgeTTS", let edge = VoiceServices.edgeFallback(for: voice) { candidates.append(edge) }
            var failures: [String] = []
            var retriedRateLimit = false
            var lastError: Error?
            var index = 0
            while index < candidates.count {
                let candidate = candidates[index]
                do {
                    self.enter(.synthesizing(provider: candidate.provider))
                    let settings = self.store.snapshot.voiceProviderSettings?[candidate.provider] ?? VoiceProviderSettings()
                    var actual = job
                    actual?.voice = candidate; actual?.catalogVoice = nil
                    self.fallbackNote = failures.isEmpty ? nil : "已使用备用声音：" + failures.joined(separator: "；") + " → " + candidate.provider + " / " + candidate.voiceID
                    // A rate-limited primary is the one switch users cannot infer; surface it (#133).
                    if retriedRateLimit, index > 0 { self.fallbackNotice = self.fallbackNote }
                    self.updateAudioGate()
                    let rate = max(0.5, min(2, candidate.rate / 0.5))
                    let beforeStart = {
                        if let actual {
                            do { try self.store.started(actual, fallback: self.fallbackNote) }
                            catch { throw PlaybackPersistenceFailure() }
                        }
                    }
                    let onStart = {
                        if let actual {
                            self.current = actual; self.announcedJobID = actual.id; self.onReportPlayback?(actual)
                        }
                        self.enter(.playing(voice: candidate.voiceID))
                    }
                    if self.streamingProviders.contains(candidate.provider) {
                        try await self.audioExecution.runPieces(volume: candidate.volume, rate: rate, pieces: {
                            try await self.services.synthesizePieces(text, voice: candidate, settings: settings)
                        }, beforeStart: beforeStart, onStart: onStart)
                    } else {
                        try await self.audioExecution.run(volume: candidate.volume, rate: rate, generate: {
                            try await self.services.synthesize(text, voice: candidate, settings: settings)
                        }, beforeStart: beforeStart, onStart: onStart)
                    }
                    guard self.cloudGeneration == generation else { return }
                    if let actual { self.finish(actual, .played) }
                    else { self.endCloudPreview("试听播放结束") }
                    return
                } catch {
                    guard !Task.isCancelled, self.cloudGeneration == generation else { return }
                    if error is PlaybackPersistenceFailure {
                        if let job { self.finish(job, .failed, "无法保存播放状态，已停止") }
                        return
                    }
                    if let interrupted = error as? AudioExecution.StreamInterrupted {
                        let message = "朗读中途生成失败，已停止：" + VoiceServices.message(interrupted.underlying)
                        if let actual = self.current { self.finish(actual, .failed, message, reason: PlaybackFailureReason(interrupted.underlying)) }
                        else { self.endCloudPreview(message) }
                        return
                    }
                    if let failure = error as? AudioExecution.Failure {
                        switch failure {
                        case .decode, .resumeRejected:
                            let message = failure == .decode ? "音频解码失败，未自动换声" : "音频恢复播放失败"
                            if let actual = self.current { self.finish(actual, .failed, message, reason: PlaybackFailureReason(failure)) }
                            else { self.endCloudPreview(message) }
                            return
                        case .startRejected:
                            if let job {
                                do {
                                    try self.store.update { state in
                                        guard let index = state.reports.firstIndex(where: { $0.id == job.reportID }) else { throw InboxFailure.missingReport }
                                        state.reports[index].actualVoice = nil
                                        state.reports[index].voiceFallback = nil
                                        state.reports[index].playback = .queued
                                    }
                                } catch { self.finish(job, .failed, "无法保存播放失败状态，已停止"); return }
                            }
                        }
                    }
                    // Only the primary voice, only before any audio, only once (#133).
                    if index == 0, !retriedRateLimit, Self.isRateLimited(error) {
                        retriedRateLimit = true
                        guard await self.backOff(provider: candidate.provider, generation: generation) else { return }
                        continue
                    }
                    failures.append(Self.failureEntry(provider: candidate.provider, error: error))
                    lastError = error
                    index += 1
                }
            }
            guard !Task.isCancelled, self.cloudGeneration == generation else { return }
            // Edge TTS is the keyless, unofficial tier: when it fails, always switch to the
            // built-in system voice so a user without any API key still hears the report.
            if Self.usesSystemFallback(voice), let system = Self.systemFallbackVoice(language: voice.language) {
                let fallback = VoiceProfile(voiceID: system.identifier, language: system.language, rate: voice.rate, volume: voice.volume)
                self.cloudActive = false
                self.fallbackNote = Self.systemFallbackNote(voice: voice, failures: failures)
                self.fallbackNotice = self.fallbackNote
                if var actual = job {
                    actual.voice = fallback; actual.catalogVoice = nil
                    self.begin(actual)
                } else {
                    self.previewProfile = fallback; self.remaining = [text]
                    self.speakNext(voice: system, profile: fallback)
                }
            } else {
                let message = failures.joined(separator: "；") + (Self.usesSystemFallback(voice) ? "；没有可用的同语言备用声音。" : "；未开启备用声音，未换声。")
                if let job { self.finish(job, .failed, message, reason: PlaybackFailureReason(lastError)) }
                else { self.endCloudPreview(message) }
            }
        }
    }
    nonisolated static func isRateLimited(_ error: Error) -> Bool {
        (error as? SpeechSynthesisFailure) == .rateLimited
    }
    /// Fallback reason per candidate; a rate limit names itself so the switch is explainable.
    static func failureEntry(provider: String, error: Error) -> String {
        isRateLimited(error) ? LineupCatalog.providerName(provider) + " 限流" : provider + "：" + VoiceServices.message(error)
    }
    /// Waits for the retry while showing a countdown. Pause suspends the wait and resuming retries
    /// at once; skip or cancel ends it. Returns false when the attempt is no longer current.
    private func backOff(provider: String, generation: UUID) async -> Bool {
        let retryAt = now().addingTimeInterval(retryDelay())
        enter(.backingOff(provider: provider, retryAt: retryAt))
        var pausedMeanwhile = false
        while true {
            guard !Task.isCancelled, cloudGeneration == generation else { return false }
            if isPaused { pausedMeanwhile = true }
            else if pausedMeanwhile || now() >= retryAt { return true }
            do { try await sleep(Self.backoffTick) } catch { return false }
        }
    }
    static func usesSystemFallback(_ voice: VoiceProfile) -> Bool {
        voice.allowsFallback || voice.provider == VoiceProvider.edgeTTS.rawValue
    }
    static func systemFallbackVoice(language: String) -> AVSpeechSynthesisVoice? {
        guard let system = AVSpeechSynthesisVoice(language: language), system.language.prefix(2) == language.prefix(2) else { return nil }
        return system
    }
    static func systemFallbackNote(voice: VoiceProfile, failures: [String]) -> String {
        let reason = failures.joined(separator: "；")
        if voice.provider == VoiceProvider.edgeTTS.rawValue {
            return "Edge TTS 暂不可用，已改用系统声音朗读" + (reason.isEmpty ? "" : "（" + reason + "）")
        }
        return "已使用系统备用声音：" + reason
    }
    private func endCloudPreview(_ message: String) {
        cancelCloud(); previewing = false; previewProfile = nil; fallbackNote = nil
        isSpeaking = false; status = message; phase = restingPhase; pump()
    }
    private func began(_ identifier: ObjectIdentifier) {
        guard activeUtterance == identifier else { return }
        if isPaused {
            _ = synthesizer.pauseSpeaking(at: .immediate)
            return
        }
        if let job = current, announcedJobID != job.id {
            guard !doNotDisturb else {
                _ = synthesizer.pauseSpeaking(at: .immediate)
                return
            }
            announcedJobID = job.id
            onReportPlayback?(job)
        }
        isSpeaking = true
        let profile = current?.voice ?? previewProfile
        let voiceName = profile.flatMap { AVSpeechSynthesisVoice(identifier: $0.voiceID)?.name }
        enter(.playing(voice: voiceName))
    }
    nonisolated func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didStart utterance: AVSpeechUtterance) {
        let identifier = ObjectIdentifier(utterance)
        Task { @MainActor [weak self] in self?.began(identifier) }
    }
    nonisolated func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didContinue utterance: AVSpeechUtterance) {
        let identifier = ObjectIdentifier(utterance)
        Task { @MainActor [weak self] in self?.began(identifier) }
    }
    nonisolated func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didPause utterance: AVSpeechUtterance) {
        let identifier = ObjectIdentifier(utterance)
        Task { @MainActor [weak self] in
            guard let self, self.activeUtterance == identifier else { return }
            self.isSpeaking = false
        }
    }
    nonisolated func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didFinish utterance: AVSpeechUtterance) {
        let identifier = ObjectIdentifier(utterance)
        Task { @MainActor [weak self] in self?.completed(identifier) }
    }
    nonisolated func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didCancel utterance: AVSpeechUtterance) {
        let identifier = ObjectIdentifier(utterance)
        Task { @MainActor [weak self] in
            guard let self, self.activeUtterance == identifier else { return }
            if let job = self.current { self.finish(job, .failed, "系统语音意外取消，可重试") }
            else { self.isSpeaking = false; self.previewing = false; self.activeUtterance = nil; self.status = "试听已取消"; self.settlePhase() }
        }
    }
    private func completed(_ identifier: ObjectIdentifier) {
        guard activeUtterance == identifier else { return }
        isSpeaking = false
        activeUtterance = nil
        guard let profile = current?.voice ?? previewProfile, let voice = AVSpeechSynthesisVoice(identifier: profile.voiceID) else { return }
        speakNext(voice: voice, profile: profile)
    }
}
