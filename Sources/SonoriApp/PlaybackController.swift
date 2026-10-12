import AVFoundation
import Combine
import SonoriCore

@MainActor final class PlaybackController: NSObject, ObservableObject, AVSpeechSynthesizerDelegate {
    @Published private(set) var isSpeaking = false
    var onReportPlayback: ((SpeechJob) -> Void)?
    private var announcedJobID: UUID?
    var doNotDisturb = false { didSet { if !doNotDisturb { pump() } } }
    @Published private(set) var current: SpeechJob?
    @Published private(set) var status = "等待播报"
    private let store: InboxStore
    private let synthesizer: AVSpeechSynthesizer
    private var activeUtterance: ObjectIdentifier?
    private var remaining: [String] = []
    private var subscription: AnyCancellable?
    private var previewing = false
    private var preparation: Task<Void, Never>?
    private let processText: @Sendable (String, ReadingSettings, TextServiceSettings) async throws -> ProcessedText

    init(store: InboxStore, synthesizer: AVSpeechSynthesizer = AVSpeechSynthesizer(), processText: @escaping @Sendable (String, ReadingSettings, TextServiceSettings) async throws -> ProcessedText = { text, reading, service in
        guard let key = TextServiceCredentials.read(service.id) else { throw TextProcessingFailure.missingKey }
        return try await ReportTextService().generate(text: text, reading: reading, service: service, key: key)
    }) {
        self.synthesizer = synthesizer
        self.processText = processText
        self.store = store
        super.init()
        synthesizer.delegate = self
        subscription = store.$snapshot.sink { [weak self] _ in
            Task { @MainActor [weak self] in self?.pump() }
        }
    }
    var isPlatformPaused: Bool { synthesizer.isPaused }
    static var voices: [AVSpeechSynthesisVoice] { AVSpeechSynthesisVoice.speechVoices().sorted { ($0.language, $0.name) < ($1.language, $1.name) } }
    static var defaultVoice: VoiceProfile? {
        guard let voice = AVSpeechSynthesisVoice(language: "zh-CN") ?? voices.first else { return nil }
        return VoiceProfile(voiceID: voice.identifier, language: voice.language)
    }
    func pump() {
        // Scheduled quiet hours only suppress automatic receipt, as before M1;
        // explicitly queued history replays remain available.
        guard !doNotDisturb, !store.snapshot.paused else { return }
        if let job = current {
            guard preparation == nil, let voice = AVSpeechSynthesisVoice(identifier: job.voice.voiceID) else { return }
            if activeUtterance == nil { speakNext(voice: voice, profile: job.voice) }
            else if announcedJobID == nil && synthesizer.isPaused { _ = synthesizer.continueSpeaking() }
            return
        }
        guard !previewing, let job = store.snapshot.queue.first else { return }
        guard job.catalogVoice == nil else {
            finish(job, .failed, "所选目录音色尚待 M3 接入播放；未替换为系统声音。请在阵容选择系统音色。"); return
        }
        guard let voice = AVSpeechSynthesisVoice(identifier: job.voice.voiceID), voice.language == job.voice.language else {
            finish(job, .failed, "指定系统声音缺失或语言不匹配；请重新选择音色。"); return
        }
        let reading = job.reading ?? ReadingSettings()
        guard reading.language.accepts(voice.language) else {
            finish(job, .failed, "朗读语言与指定音色不兼容；请在声音设置选择兼容音色，未自动替换。"); return
        }
        current = job
        if job.preparedText != nil || (!reading.summary && reading.language == .original) {
            begin(job, voice: voice); return
        }
        status = "正在准备摘要／译文"
        preparation = Task { [weak self] in
            guard let self else { return }
            do {
                guard let service = job.textService else { throw TextProcessingFailure.configuration }
                let result = try await self.processText(job.text, reading, service)
                try Task.checkCancellation()
                guard self.current?.id == job.id else { return }
                try self.store.prepared(job, result: result, text: result.text)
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
            self.begin(prepared, voice: voice)
        }
    }
    private func begin(_ job: SpeechJob, voice: AVSpeechSynthesisVoice) {
        let text = job.preparedText ?? job.text
        guard text.count <= 11800 else { finish(job, .failed, "朗读文本超过 11800 字符；原文已保留，未截断播报。"); return }
        current = job
        remaining = Self.chunks(job.name + "。" + text)
        speakNext(voice: voice, profile: job.voice)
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
            else { previewing = false; status = "试听播放结束"; pump() }
            return
        }
        if let job = current {
            if store.snapshot.paused { status = "已暂停"; return }
            if doNotDisturb && announcedJobID != job.id { status = "勿扰中 · 已准备，等待播报"; return }
            if announcedJobID != job.id {
                // Preserve the inbox's existing write-before-speech failure boundary.
                do { try store.started(job) }
                catch { current = nil; remaining = []; status = "无法保存播放状态，已停止"; return }
            }
        }
        let utterance = AVSpeechUtterance(string: remaining.removeFirst())
        utterance.voice = voice; utterance.rate = profile.rate; utterance.volume = profile.volume
        activeUtterance = ObjectIdentifier(utterance)
        status = "等待系统语音开始"
        synthesizer.speak(utterance)
    }
    private var previewProfile: VoiceProfile?
    func preview(_ profile: AgentProfile) {
        guard profile.catalogVoice == nil else { status = "此目录音色尚待 M3 接入试听，未替换为系统声音。"; return }
        guard current == nil, !previewing else { status = "请先停止当前播放再试听"; return }
        guard let voice = AVSpeechSynthesisVoice(identifier: profile.voice.voiceID), voice.language == profile.voice.language else { status = "指定系统声音不可用"; return }
        previewing = true; previewProfile = profile.voice
        let sample: String
        if profile.voice.language.hasPrefix("en") { sample = "This is a voice preview for \(profile.name). Receiving a report does not mean the task is complete." }
        else if profile.voice.language.hasPrefix("ja") { sample = "これは \(profile.name) の音声サンプルです。報告の受信はタスクの完了を意味しません。" }
        else { sample = "这是 \(profile.name) 的声音试听示例。收到回报不表示任务已经完成。" }
        remaining = [sample]
        speakNext(voice: voice, profile: profile.voice)
    }
    func togglePause() {
        do {
            let pause = !store.snapshot.paused
            try store.update { $0.paused = pause }
            if pause { isSpeaking = false; _ = synthesizer.pauseSpeaking(at: .immediate); status = "已暂停" }
            else {
                status = "继续播放"
                if previewing || !doNotDisturb || announcedJobID != nil { _ = synthesizer.continueSpeaking() }
                pump()
            }
        } catch { status = "暂停状态保存失败" }
    }
    func skip() {
        let job = current
        preparation?.cancel(); preparation = nil
        isSpeaking = false
        activeUtterance = nil; remaining = []; previewing = false; previewProfile = nil
        _ = synthesizer.stopSpeaking(at: .immediate)
        if let job { finish(job, .skipped) }
        else { status = "已停止试听"; pump() }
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
    private func finish(_ job: SpeechJob, _ state: PlaybackState, _ failure: String? = nil) {
        do {
            try store.finish(job, state: state, failure: failure)
            preparation?.cancel(); preparation = nil
            isSpeaking = false
            current = nil; announcedJobID = nil; activeUtterance = nil
            status = failure ?? (state == .played ? "播放结束" : "已跳过")
            pump()
        } catch { status = "播放结果无法保存；请检查磁盘，重启后可手动恢复" }
    }
    private func began(_ identifier: ObjectIdentifier) {
        guard activeUtterance == identifier else { return }
        if current != nil && store.snapshot.paused {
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
        status = voiceName.map { "播放中 · \($0)" } ?? "播放中"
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
            else { self.isSpeaking = false; self.previewing = false; self.activeUtterance = nil; self.status = "试听已取消" }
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
