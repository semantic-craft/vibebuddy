import AVFoundation
import Combine
import OSLog
import SonoriCore
import SonoriAudio

/// One line per finished report: state, platform, provider and reason code, keyed like the hook
/// log (`Report.logKey`). Never the report text, failure message or identities.
private let playbackLog = Logger(subsystem: "Sonori", category: "Playback")

@MainActor final class PlaybackController: NSObject, ObservableObject, AVSpeechSynthesizerDelegate {
    @Published private(set) var isSpeaking = false
    var onReportPlayback: ((SpeechJob) -> Void)?
    private let services: VoiceServices
    private let audioExecution: AudioExecution
    private let cloudQueue = CompletionSpeechQueue()
    var doNotDisturb = false { didSet { updateAudioGate(); if !doNotDisturb { pump() } } }
    /// The report in flight, published for the panel and lineup; follows `session`.
    @Published private(set) var current: SpeechJob?
    /// The report behind a `.failed` phase and its reason; cleared when the next lifecycle starts (#307).
    @Published private(set) var lastFailure: PlaybackFailure?
    /// The playback in flight, report or preview; the single source of what is running.
    private var session: PlaybackSession? {
        didSet { if session?.job != current { current = session?.job } }
    }
    @Published private(set) var status = "等待朗读"
    /// Lifecycle source for the menu panel, capsule and VoiceOver (#130).
    @Published private(set) var phase: PlaybackPhase = .idle
    /// User-visible notice when Sonori switched voices on its own (e.g. Edge TTS → system).
    @Published private(set) var fallbackNotice: String?
    private let store: InboxStore
    private let synthesizer: AVSpeechSynthesizer
    private var subscription: AnyCancellable?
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
                let key = try await TextServiceCredentials.shared.summaryKey(for: selected) { await services.storedKey(.gemini) }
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
    var isPreviewing: Bool { session?.preview != nil }
    /// What the running preview plays, nil while a report plays or nothing does (#321).
    var previewTarget: PreviewTarget? { session?.preview?.target }
    var pendingCount: Int { store.snapshot.queue.filter { $0.id != current?.id }.count }
    var isPaused: Bool { session?.preview?.paused ?? store.snapshot.paused }
    var isPlatformPaused: Bool {
        if case .cloud = session?.stage { isPaused } else { synthesizer.isPaused }
    }
    static var voices: [AVSpeechSynthesisVoice] { AVSpeechSynthesisVoice.speechVoices().sorted { ($0.language, $0.name) < ($1.language, $1.name) } }
    static var defaultVoice: VoiceProfile? {
        guard let voice = AVSpeechSynthesisVoice(language: "zh-CN") ?? voices.first else { return nil }
        return VoiceProfile(voiceID: voice.identifier, language: voice.language)
    }
    /// A finished report whose result could not be saved yet; retried on the next pump.
    private var pendingFinish: (job: SpeechJob, state: PlaybackState, failure: String?)?
    /// Enter a lifecycle phase; its wording replaces any one-off notice.
    private func enter(_ next: PlaybackPhase) {
        phase = next
        lastFailure = nil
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
        guard session == nil else { return }
        if case .failed = phase { return }
        phase = restingPhase
    }
    private func updateAudioGate() {
        audioExecution.update(paused: isPaused, startBlocked: !isPreviewing && doNotDisturb)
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
        if let session {
            // Only a system-voice report resumes here; previews and cloud audio drive themselves.
            guard let job = session.job, case .system(let utterance, _) = session.stage,
                  let voice = AVSpeechSynthesisVoice(identifier: job.voice.voiceID) else { return }
            if utterance == nil { speakNext(voice: voice, profile: job.voice) }
            else if !session.announced && synthesizer.isPaused { _ = synthesizer.continueSpeaking() }
            return
        }
        guard var job = store.snapshot.queue.first else { return }
        job.voice = job.voice.binding(job.catalogVoice).forReading(job.reading?.language ?? .original)
        fallbackNotice = nil
        if job.tier == .cue { startChime(job); return }
        if let refusal = SpeechPlan.admit(job) { refuse(job, refusal); return }
        let reading = job.reading ?? ReadingSettings()
        guard SpeechPlan.needsPreparation(job) else { begin(job); return }
        enter(.preparing)
        let preparation = Task { [weak self] in
            guard let self else { return }
            do {
                guard let service = job.textService else { throw TextProcessingFailure.configuration }
                var styled = reading
                styled.contentStyle = self.store.contentStyle.configuration
                styled.styleWording = Self.styleWording(for: job.voice, reading: reading, personas: PersonaLibrary.shared.catalog)
                let result = try await self.processText(job.text, styled, service, job.requirementContext)
                try Task.checkCancellation()
                guard self.current?.id == job.id else { return }
                try self.store.prepared(job, result: result, text: result.text, failure: result.fallbackReason)
            } catch {
                guard !Task.isCancelled, self.current?.id == job.id else { return }
                let refusal = SpeechPlan.Refusal.text(error)
                // A requested translation must not be replaced by original text in the target voice.
                if reading.language != .original {
                    self.refuse(job, refusal); return
                }
                do { try self.store.prepared(job, result: nil, text: job.text, failure: refusal.message + " 本次回退朗读原文。") }
                catch { self.finish(job, .failed, "文本处理结果无法保存。", code: "persistence"); return }
            }
            guard let prepared = self.store.snapshot.queue.first(where: { $0.id == job.id }), self.current?.id == job.id else { return }
            self.begin(prepared)
        }
        session = PlaybackSession(subject: .report(job), stage: .preparing(preparation))
    }
    /// Moves the session on to its next subject and stage; announcement, fallback note and
    /// pause memory carry over, so a fallback voice continues the same report.
    private func advance(_ subject: PlaybackSession.Subject, _ stage: PlaybackSession.Stage) {
        if session == nil { session = PlaybackSession(subject: subject, stage: stage) }
        else { session?.subject = subject; session?.stage = stage }
    }
    private func isCloud(_ generation: UUID) -> Bool { session?.isCloud(generation) == true }
    private func startChime(_ job: SpeechJob) {
        let generation = UUID()
        advance(.report(job), .cloud(generation: generation))
        cloudQueue.enqueue(id: job.id.uuidString) { [weak self] in
            guard let self else { return }
            do {
                self.updateAudioGate()
                try await self.audioExecution.run(volume: job.voice.volume, generate: {
                    ChimeAudio.wave(job.chime ?? .bell)
                }, beforeStart: {
                    try self.store.started(job)
                }, onStart: {
                    self.session?.announced = true
                    self.enter(.cue(label: (job.chime ?? .bell).label))
                    self.onReportPlayback?(job)
                })
                guard self.isCloud(generation) else { return }
                self.finish(job, .played)
            } catch {
                guard !Task.isCancelled, self.isCloud(generation) else { return }
                self.finish(job, .failed, "提示音播放失败；回报已保留。", code: "chime")
            }
        }
    }

    private func begin(_ queuedJob: SpeechJob) {
        var job = queuedJob; job.voice = job.voice.binding(job.catalogVoice).forReading(job.reading?.language ?? .original)
        let spoken: String
        switch SpeechPlan.utterance(for: job) {
        case .success(let text): spoken = text
        case .failure(let refusal): refuse(job, refusal); return
        }
        if job.voice.provider != "system" {
            startCloud(text: spoken, subject: .report(job))
            return
        }
        guard let voice = AVSpeechSynthesisVoice(identifier: job.voice.voiceID) else {
            finish(job, .failed, "指定系统声音不可用", code: "systemVoiceUnavailable"); return
        }
        advance(.report(job), .system(utterance: nil, remaining: SpeechPlan.chunks(spoken)))
        speakNext(voice: voice, profile: job.voice)
    }
    /// A report that will not be read. A finished one first says so in its own voice, so a failed
    /// summary or a language that does not fit the voice is never silent; it then ends failed
    /// with the refusal's reason either way. No notice for openings or when the voice itself
    /// cannot speak; in quiet hours it waits like any report.
    private func refuse(_ job: SpeechJob, _ refusal: SpeechPlan.Refusal) {
        guard let cause = refusal.cause, job.phase != .started,
              let line = SpeechPlan.notice(for: job, cause: cause) else {
            return finish(job, .failed, refusal.message, code: refusal.code)
        }
        if job.voice.provider != "system" { return startNotice(line, job: job, refusal: refusal) }
        guard let voice = AVSpeechSynthesisVoice(identifier: job.voice.voiceID) else {
            return finish(job, .failed, refusal.message, code: refusal.code)
        }
        advance(.report(job), .system(utterance: nil, remaining: [line]))
        session?.notice = refusal
        speakNext(voice: voice, profile: job.voice)
    }
    /// One attempt in the bound voice: no retry and no other voice. The report is never marked
    /// started, since its own text is not what plays.
    private func startNotice(_ line: String, job: SpeechJob, refusal: SpeechPlan.Refusal) {
        let generation = UUID()
        advance(.report(job), .cloud(generation: generation))
        session?.notice = refusal
        cloudQueue.enqueue(id: job.id.uuidString) { [weak self] in
            guard let self else { return }
            let voice = job.voice
            var outcome = "spoken"
            do {
                self.enter(.synthesizing(provider: voice.provider))
                self.updateAudioGate()
                let settings = self.store.snapshot.voiceProviderSettings?[voice.provider] ?? VoiceProviderSettings()
                try await self.audioExecution.run(volume: voice.volume, rate: Self.cloudRate(voice), generate: {
                    try await self.services.synthesize(line, voice: voice, settings: settings)
                }, beforeStart: {}, onStart: {
                    self.session?.announced = true
                    self.enter(.playing(voice: voice.voiceID))
                })
            } catch { outcome = "failed" }
            guard !Task.isCancelled, self.isCloud(generation) else { return }
            self.finish(job, .failed, refusal.message, code: refusal.code, notice: outcome)
        }
    }
    private static func cloudRate(_ voice: VoiceProfile) -> Float { max(0.5, min(2, voice.rate / 0.5)) }
    private func speakNext(voice: AVSpeechSynthesisVoice, profile: VoiceProfile) {
        guard let session, case .system(_, var remaining) = session.stage, !remaining.isEmpty else {
            if let job = current, let notice = self.session?.notice { finish(job, .failed, notice.message, code: notice.code, notice: "spoken") }
            else if let job = current { finish(job, .played) }
            else { session = nil; status = "试听播放结束"; pump() }
            return
        }
        if isPaused { enter(.paused); return }
        if let job = session.job {
            if doNotDisturb && !session.announced { enter(.held); return }
            if !session.announced, session.notice == nil {
                // Preserve the inbox's existing write-before-speech failure boundary.
                do { try store.started(job, fallback: session.fallbackNote) }
                catch { self.session = nil; status = "无法保存播放状态，已停止"; phase = restingPhase; return }
            }
        }
        let utterance = AVSpeechUtterance(string: remaining.removeFirst())
        utterance.voice = voice; utterance.rate = profile.rate; utterance.volume = profile.volume
        let effects = PersonaResolution(voice: profile, reading: ReadingSettings(), catalog: PersonaLibrary.shared.catalog)
        utterance.rate = effects.systemRate(profile.rate)
        utterance.pitchMultiplier = effects.systemPitch
        self.session?.stage = .system(utterance: ObjectIdentifier(utterance), remaining: remaining)
        enter(.awaitingSystemVoice)
        synthesizer.speak(utterance)
    }
    /// The selected persona; delivery capabilities are resolved separately.
    static func persona(for voice: VoiceProfile, personas: PersonaCatalog) -> Persona? {
        return personas[voice.style]
    }
    static func voiceLanguage(_ code: String) -> VoiceLanguage? {
        VoiceLanguage.allCases.first { code.lowercased().hasPrefix($0.rawValue) }
    }
    /// Summary wording follows the spoken language: the target, or the voice's when reading the original language.
    static func styleWording(for voice: VoiceProfile, reading: ReadingSettings, personas: PersonaCatalog) -> String? {
        PersonaResolution(voice: voice, reading: reading, catalog: personas).wording
    }
    static func styledPreview(_ voice: VoiceProfile, personas: PersonaCatalog) -> String? {
        PersonaResolution(voice: voice, reading: ReadingSettings(), catalog: personas).previewLine
    }
    /// Hears the speaker as it is, or (#263 对比试听) with another delivery on the same voice and
    /// persona: `delivery` is a preset id, `""` for the persona's own, nil for what is saved.
    @discardableResult func preview(_ selected: AgentProfile, delivery: String? = nil) -> Bool {
        var profile = store.resolvedProfile(selected)
        let reading = profile.reading ?? store.inheritedReading(for: profile.id.source)
        profile.voice = profile.voice.binding(profile.catalogVoice).forReading(reading.language)
        if profile.voice.style == nil { profile.voice.style = store.snapshot.persona }
        if let delivery { profile.voice.delivery = delivery.isEmpty ? nil : delivery; profile.voice.deliveryCue = nil }
        guard session == nil else { status = "请先停止当前播放再试听"; return false }
        fallbackNotice = nil
        var sample: String
        if profile.voice.language.hasPrefix("en") { sample = "This is a voice preview for \(profile.name). Receiving a report does not mean the task is complete." }
        else if profile.voice.language.hasPrefix("ja") { sample = "これは \(profile.name) の音声サンプルです。報告の受信はタスクの完了を意味しません。" }
        else if profile.voice.language.hasPrefix("ko") { sample = VoiceLanguage.korean.readAloudPreview }
        else { sample = "这是 \(profile.name) 的声音试听示例。收到回报不表示任务已经完成。" }
        // A neutral line cannot demonstrate a persona.
        if let styled = Self.styledPreview(profile.voice, personas: PersonaLibrary.shared.catalog) { sample = styled }
        let target = PreviewTarget(speaker: selected.id, delivery: delivery)
        if profile.voice.provider != "system" {
            startCloud(text: sample, subject: .preview(.init(voice: profile.voice, target: target))); return true
        }
        guard let voice = AVSpeechSynthesisVoice(identifier: profile.voice.voiceID), voice.language == profile.voice.language else {
            status = "指定系统声音不可用"; return false
        }
        session = PlaybackSession(subject: .preview(.init(voice: profile.voice, target: target)), stage: .system(utterance: nil, remaining: [sample]))
        speakNext(voice: voice, profile: profile.voice)
        return true
    }
    func togglePause() {
        do {
            let pause = !isPaused
            try store.update { $0.paused = pause }
            session?.preview?.paused = pause
            updateAudioGate()
            if pause {
                isSpeaking = false; _ = synthesizer.pauseSpeaking(at: .immediate)
                if phase != .paused { session?.phaseBeforePause = phase }
                enter(.paused)
            } else {
                status = "继续播放"
                // Resume where the lifecycle was; a later transition overrides this.
                phase = Self.resumedPhase(session?.phaseBeforePause, resting: restingPhase)
                session?.phaseBeforePause = nil
                if isPreviewing || !doNotDisturb || session?.announced == true { _ = synthesizer.continueSpeaking() }
                if let profile = session?.preview?.voice, case .system(.none, _) = session?.stage,
                   let voice = AVSpeechSynthesisVoice(identifier: profile.voiceID) {
                    speakNext(voice: voice, profile: profile)
                }
                pump()
            }
        } catch { status = "暂停状态保存失败" }
    }
    func skip() {
        let job = current, notice = session?.notice
        endSession()
        isSpeaking = false
        _ = synthesizer.stopSpeaking(at: .immediate)
        // Skipping a notice does not make its report skipped: the reason it was not read stays.
        if let job, let notice { finish(job, .failed, notice.message, code: notice.code, notice: "skipped") }
        else if let job { finish(job, .skipped) }
        else { status = "已停止试听"; pump() }
    }
    func cancelTextPreparation() {
        guard case .preparing = session?.stage, let job = current else { return }
        finish(job, .failed, "文本服务已关闭，当前处理已取消；原文保留。", code: "textServiceClosed")
    }
    func stopAll() {
        do { try store.update { $0.paused = true }; try store.removePending(except: current?.id); skip() }
        catch { status = "停止状态保存失败" }
    }
    /// `code` is the failure's stable reason for the log; `notice` how its spoken notice ended.
    private func finish(_ job: SpeechJob, _ state: PlaybackState, _ failure: String? = nil, code: String? = nil,
                        reason: PlaybackFailureReason = .other, notice: String? = nil) {
        let key = store.snapshot.reports.first { $0.id == job.reportID }?.logKey ?? "-"
        let detail = (state == .failed ? " " + (code ?? "other") : "") + (notice.map { " notice=" + $0 } ?? "")
        playbackLog.notice("\(state.rawValue, privacy: .public) \(job.source ?? "-", privacy: .public) \(job.voice.provider, privacy: .public)\(detail, privacy: .public) report \(key, privacy: .public)")
        endSession()
        isSpeaking = false
        phase = state == .failed ? .failed(provider: job.voice.provider, reason: reason) : restingPhase
        lastFailure = state == .failed ? PlaybackFailure(reportID: job.reportID, message: failure ?? phase.statusText ?? "播放失败") : nil
        do {
            try store.finish(job, state: state, failure: failure)
            status = failure ?? (state == .played ? "播放结束" : "已跳过")
            pump()
        } catch {
            pendingFinish = (job, state, failure)
            status = "播放结果无法保存；磁盘恢复后可暂停／继续重试"
        }
    }
    /// Stops whatever the session is running and drops it; cloud work is cancelled even when the
    /// session already moved on, as before.
    private func endSession() {
        if case .preparing(let task) = session?.stage { task.cancel() }
        cloudQueue.cancel(); audioExecution.cancel()
        session = nil
    }
    private struct PlaybackPersistenceFailure: Error {}
    private func startCloud(text: String, subject: PlaybackSession.Subject) {
        let generation = UUID()
        advance(subject, .cloud(generation: generation))
        let voice = subject.voice
        let job: SpeechJob? = if case .report(let job) = subject { job } else { nil }
        cloudQueue.enqueue(id: job?.id.uuidString ?? generation.uuidString) { [weak self] in
            guard let self else { return }
            let candidates = SpeechPlan.cloudCandidates(for: voice)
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
                    let note = SpeechPlan.fallbackNote(failures: failures, candidate: candidate)
                    self.session?.fallbackNote = note
                    // A rate-limited primary is the one switch users cannot infer; surface it (#133).
                    if retriedRateLimit, index > 0 { self.fallbackNotice = note }
                    self.updateAudioGate()
                    let rate = Self.cloudRate(candidate)
                    let beforeStart = {
                        if let actual {
                            do { try self.store.started(actual, fallback: note) }
                            catch { throw PlaybackPersistenceFailure() }
                        }
                    }
                    let onStart = {
                        if let actual, self.isCloud(generation) {
                            self.session?.subject = .report(actual); self.session?.announced = true
                            self.onReportPlayback?(actual)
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
                    guard self.isCloud(generation) else { return }
                    if let actual { self.finish(actual, .played) }
                    else { self.endCloudPreview("试听播放结束") }
                    return
                } catch {
                    guard !Task.isCancelled, self.isCloud(generation) else { return }
                    if error is PlaybackPersistenceFailure {
                        if let job { self.finish(job, .failed, "无法保存播放状态，已停止", code: "persistence") }
                        return
                    }
                    if let interrupted = error as? AudioExecution.StreamInterrupted {
                        let message = "朗读中途生成失败，已停止：" + VoiceServices.message(interrupted.underlying)
                        if let actual = self.current { self.finish(actual, .failed, message, code: "streamInterrupted", reason: PlaybackFailureReason(interrupted.underlying)) }
                        else { self.endCloudPreview(message) }
                        return
                    }
                    if let failure = error as? AudioExecution.Failure {
                        switch failure {
                        case .decode, .resumeRejected:
                            let message = failure == .decode ? "音频解码失败，未自动换声" : "音频恢复播放失败"
                            if let actual = self.current { self.finish(actual, .failed, message, code: failure == .decode ? "audioDecode" : "audioResume", reason: PlaybackFailureReason(failure)) }
                            else { self.endCloudPreview(message) }
                            return
                        case .startRejected:
                            if let job {
                                do { try self.store.notStarted(job) }
                                catch { self.finish(job, .failed, "无法保存播放失败状态，已停止", code: "persistence"); return }
                            }
                        }
                    }
                    // Only the primary voice, only before any audio, only once (#133).
                    if index == 0, !retriedRateLimit, SpeechPlan.isRateLimited(error) {
                        retriedRateLimit = true
                        guard await self.backOff(provider: candidate.provider, generation: generation) else { return }
                        continue
                    }
                    failures.append(SpeechPlan.failureEntry(provider: candidate.provider, error: error))
                    lastError = error
                    index += 1
                }
            }
            guard !Task.isCancelled, self.isCloud(generation) else { return }
            switch SpeechPlan.afterCloudFailures(voice: voice, failures: failures) {
            case let .system(system, fallback, note):
                self.session?.fallbackNote = note
                self.fallbackNotice = note
                if var actual = job {
                    actual.voice = fallback; actual.catalogVoice = nil
                    self.begin(actual)
                } else {
                    var preview = self.session?.preview ?? .init(voice: fallback)
                    preview.voice = fallback
                    self.advance(.preview(preview), .system(utterance: nil, remaining: [text]))
                    self.speakNext(voice: system, profile: fallback)
                }
            case .failed(let message):
                let reason = PlaybackFailureReason(lastError)
                if let job { self.finish(job, .failed, message, code: "synthesis.\(reason)", reason: reason) }
                else { self.endCloudPreview(message) }
            }
        }
    }
    /// Waits for the retry while showing a countdown. Pause suspends the wait and resuming retries
    /// at once; skip or cancel ends it. Returns false when the attempt is no longer current.
    private func backOff(provider: String, generation: UUID) async -> Bool {
        let retryAt = now().addingTimeInterval(retryDelay())
        enter(.backingOff(provider: provider, retryAt: retryAt))
        var pausedMeanwhile = false
        while true {
            guard !Task.isCancelled, isCloud(generation) else { return false }
            if isPaused { pausedMeanwhile = true }
            else if pausedMeanwhile || now() >= retryAt { return true }
            do { try await sleep(Self.backoffTick) } catch { return false }
        }
    }
    private func endCloudPreview(_ message: String) {
        endSession()
        isSpeaking = false; status = message; phase = restingPhase; pump()
    }
    private func began(_ identifier: ObjectIdentifier) {
        guard let session, session.isSpeaking(identifier) else { return }
        if isPaused {
            _ = synthesizer.pauseSpeaking(at: .immediate)
            return
        }
        if let job = session.job, !session.announced {
            guard !doNotDisturb else {
                _ = synthesizer.pauseSpeaking(at: .immediate)
                return
            }
            self.session?.announced = true
            if session.notice == nil { onReportPlayback?(job) }
        }
        isSpeaking = true
        let voiceName = AVSpeechSynthesisVoice(identifier: session.voice.voiceID)?.name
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
            guard let self, self.session?.isSpeaking(identifier) == true else { return }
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
            guard let self, self.session?.isSpeaking(identifier) == true else { return }
            if let job = self.current, let notice = self.session?.notice { self.finish(job, .failed, notice.message, code: notice.code, notice: "cancelled") }
            else if let job = self.current { self.finish(job, .failed, "系统语音意外取消，可重试", code: "systemVoiceCancelled") }
            else { self.isSpeaking = false; self.session = nil; self.status = "试听已取消"; self.settlePhase() }
        }
    }
    private func completed(_ identifier: ObjectIdentifier) {
        guard case .system(identifier?, let remaining)? = session?.stage else { return }
        isSpeaking = false
        session?.stage = .system(utterance: nil, remaining: remaining)
        guard let profile = session?.voice, let voice = AVSpeechSynthesisVoice(identifier: profile.voiceID) else { return }
        speakNext(voice: voice, profile: profile)
    }
}
