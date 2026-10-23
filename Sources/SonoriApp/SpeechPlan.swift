import AVFoundation
import NaturalLanguage
import SonoriAudio
import SonoriCore

/// What a queued job may say and which voices it tries, decided without playing anything.
/// `PlaybackController` runs the plan: it owns timing, pause and persistence, not these rules.
@MainActor enum SpeechPlan {
    /// Why a job cannot be spoken; shown to the user and stored with the report.
    struct Refusal: Error, Equatable {
        /// The kind of reason a spoken notice names; nil when the voice itself is the problem.
        enum Cause: Equatable {
            case textService, voiceLanguage, tooLong
            func pick(_ text: String, _ language: String, _ long: String) -> String {
                switch self { case .textService: text; case .voiceLanguage: language; case .tooLong: long }
            }
        }
        let message: String
        /// Stable reason for the system log; never the message or the report text.
        let code: String
        let cause: Cause?
        init(_ message: String, code: String, cause: Cause? = nil) { self.message = message; self.code = code; self.cause = cause }
        /// A summary or translation that could not be produced.
        static func text(_ error: Error) -> Refusal {
            guard let failure = error as? TextProcessingFailure else { return Refusal("文本处理失败；原文已保留。", code: "text.unknown", cause: .textService) }
            return Refusal(failure.message, code: "text." + failure.rawValue, cause: failure == .inputTooLong ? .tooLong : .textService)
        }
    }

    /// Checks that need neither text processing nor the network. `job.voice` is already bound
    /// to its catalog voice and reading language.
    static func admit(_ job: SpeechJob,
                      systemVoiceLanguage: (String) -> String? = { AVSpeechSynthesisVoice(identifier: $0)?.language }) -> Refusal? {
        if job.voice.provider == "system", systemVoiceLanguage(job.voice.voiceID) != job.voice.language {
            return Refusal("指定系统声音缺失或语言不匹配；请重新选择音色。", code: "systemVoiceMissing")
        }
        let reading = job.reading ?? ReadingSettings()
        guard reading.language != .voice else {
            return Refusal("跟随音色仅支持中、日、韩、英；请明确选择原语言或更换朗读语言。", code: "followVoiceUnsupported", cause: .voiceLanguage)
        }
        guard reading.language.accepts(job.voice.language, provider: job.voice.provider) else {
            return Refusal("朗读语言与指定音色不兼容；请在声音设置选择兼容音色，未自动替换。", code: "voiceLanguageMismatch", cause: .voiceLanguage)
        }
        return nil
    }
    /// A summary or translation has to be produced before the job can be spoken.
    static func needsPreparation(_ job: SpeechJob) -> Bool {
        let reading = job.reading ?? ReadingSettings()
        return job.preparedText == nil && (reading.summary || reading.language != .original)
    }
    /// The full spoken text of a prepared job (source prefix included), or why it is refused.
    static func utterance(for job: SpeechJob) -> Result<String, Refusal> {
        let text = job.preparedText ?? job.text
        guard text.count <= 11800 else { return .failure(Refusal("朗读文本超过 11800 字符；原文已保留，未截断朗读。", code: "textTooLong", cause: .tooLong)) }
        // Guard the final payload, including original-language and persisted prepared jobs.
        guard !job.voice.language.hasPrefix("ja") || NLLanguageRecognizer.dominantLanguage(for: text) == .japanese else {
            return .failure(Refusal("原文已保留；非日语文本不会发送给日语音色。", code: "textNotJapanese", cause: .voiceLanguage))
        }
        let spoken = spokenText(text, job: job)
        guard job.reading?.summary != true || spoken.count <= 900 else {
            return .failure(Refusal("摘要加来源前缀超过 900 字；原文已保留，未截断播报。", code: "summaryTooLong", cause: .tooLong))
        }
        return .success(spoken)
    }
    static func spokenText(_ text: String, job: SpeechJob) -> String {
        // A session's first announcement introduces it; the introduction replaces the prefix.
        if let introduction = job.introduction, !introduction.isEmpty { return introduction + text }
        // The prefix phrase, else the speaker's name; the platform is not read out on its own.
        let prefix = job.prefix.flatMap { $0.isEmpty ? nil : $0 } ?? job.name
        if job.phase == .started { return job.voice.language.hasPrefix("ja") ? "\(prefix)です。\(text)" : "\(prefix)。\(text)" }
        if job.voice.language.hasPrefix("ja") { return "\(prefix)から、\(text)との通知です。" }
        return "\(prefix)。\(text)"
    }
    /// What a finished report says in its own voice when it will not be read: who, that it was
    /// not read, and the kind of reason, in the voice's language. Nil without a line for it.
    static func notice(for job: SpeechJob, cause: Refusal.Cause) -> String? {
        guard let language = PlaybackController.voiceLanguage(job.voice.language) else { return nil }
        let name = job.prefix.flatMap { $0.isEmpty ? nil : $0 } ?? job.name
        return switch language {
        case .chinese: "\(name)的回报没有播出：" + cause.pick("摘要或翻译没有成功。", "朗读语言和音色对不上。", "内容太长。")
        case .japanese: "\(name)の報告は読み上げませんでした。" + cause.pick("要約か翻訳ができませんでした。", "読み上げの言語が音声と合っていません。", "内容が長すぎます。")
        case .english: "\(name)'s report was not read. " + cause.pick("The summary or translation failed.", "The reading language does not match the voice.", "It is too long.")
        case .korean: "\(name)의 보고를 읽지 못했습니다. " + cause.pick("요약이나 번역에 실패했습니다.", "읽기 언어가 음성과 맞지 않습니다.", "내용이 너무 깁니다.")
        }
    }
    /// System speech takes at most 700 characters per utterance.
    static func chunks(_ text: String) -> [String] {
        var result: [String] = []; var rest = text[...]
        while !rest.isEmpty {
            let end = rest.index(rest.startIndex, offsetBy: min(700, rest.count))
            result.append(String(rest[..<end])); rest = rest[end...]
        }
        return result
    }

    /// Cloud voices to try in order: the chosen voice, then its Edge stand-in when fallback is allowed.
    static func cloudCandidates(for voice: VoiceProfile) -> [VoiceProfile] {
        var candidates = [voice]
        if voice.allowsFallback, voice.provider != "edgeTTS", let edge = VoiceServices.edgeFallback(for: voice) { candidates.append(edge) }
        return candidates
    }
    nonisolated static func isRateLimited(_ error: Error) -> Bool {
        (error as? SpeechSynthesisFailure) == .rateLimited
    }
    /// Fallback reason per candidate; a rate limit names itself so the switch is explainable.
    static func failureEntry(provider: String, error: Error) -> String {
        isRateLimited(error) ? LineupCatalog.providerName(provider) + " 限流" : provider + "：" + VoiceServices.message(error)
    }
    /// Note stored with a report spoken by a later candidate than the first.
    static func fallbackNote(failures: [String], candidate: VoiceProfile) -> String? {
        failures.isEmpty ? nil : "已使用备用声音：" + failures.joined(separator: "；") + " → " + candidate.provider + " / " + candidate.voiceID
    }

    /// What follows when every cloud voice failed.
    enum Exhausted {
        /// Speak with the built-in system voice instead.
        case system(AVSpeechSynthesisVoice, VoiceProfile, note: String)
        case failed(String)
    }
    /// Edge TTS is the keyless, unofficial tier: when it fails, always switch to the built-in
    /// system voice so a user without any API key still hears the report.
    static func afterCloudFailures(voice: VoiceProfile, failures: [String]) -> Exhausted {
        if usesSystemFallback(voice), let system = systemFallbackVoice(language: voice.language) {
            let fallback = VoiceProfile(voiceID: system.identifier, language: system.language, rate: voice.rate, volume: voice.volume)
            return .system(system, fallback, note: systemFallbackNote(voice: voice, failures: failures))
        }
        return .failed(failures.joined(separator: "；") + (usesSystemFallback(voice) ? "；没有可用的同语言备用声音。" : "；未开启备用声音，未换声。"))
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
}
