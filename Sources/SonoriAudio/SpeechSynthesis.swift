import Foundation

/// One read-aloud request's settings, independent of the vendor. Qwen's region
/// and workspace ride along because they select an endpoint, not a credential.
public struct SpeechSynthesisConfiguration: Sendable, Equatable {
    public let provider: VoiceProvider
    public let model: String
    public let voice: String
    public let qwenWorkspaceID: String?
    public let qwenUseIntl: Bool
    public let language: VoiceLanguage

    public init(provider: VoiceProvider, model: String, voice: String,
                qwenWorkspaceID: String? = nil, qwenUseIntl: Bool = false,
                language: VoiceLanguage = .english) {
        self.provider = provider
        self.model = model
        self.voice = voice
        self.qwenWorkspaceID = qwenWorkspaceID
        self.qwenUseIntl = qwenUseIntl
        self.language = language
    }

    /// Preserve the explicitly assigned agent voice.
    public var effectiveVoice: String { voice }
    public var effectiveModel: String {
        VoiceCatalog.voices(.readAloud, provider).first { $0.id == voice }?.requiredModel ?? model
    }

}

/// Graded so the UI can say something the user can act on without echoing a
/// provider response, which may carry credentials.
public enum SpeechSynthesisFailure: String, Error, Sendable, Equatable {
    /// The request could not even be built — a missing key, model or voice.
    case configuration
    /// The provider refused the credential (401/403) or rejected the task.
    case rejected
    case rateLimited
    case quotaExceeded
    /// Nothing on the wire: no network, DNS, or a refused connection.
    case unreachable
    case timedOut
    /// Reached the provider, but the exchange did not produce usable audio.
    case transport
    case emptyAudio
    case excessiveAudio

}

/// Provider-agnostic text-to-speech, shaped like `RealtimeVoiceProvider`
/// (ADR-0001): one protocol, one conformance per vendor, and a read-aloud
/// player that never learns which vendor is speaking.
public protocol SpeechSynthesizer: Sendable {
    /// One bounded request. Only the supplied text leaves the app.
    func synthesize(_ text: String, apiKey: String) async throws -> Data
}

public enum SpeechSynthesis {
    /// Everything read-aloud needs to know about a vendor, in one place so a new
    /// vendor is one case plus one Kit file.
    public struct Support: Sendable {
        public let defaultModel: String
        public let defaultVoice: String
        let make: @Sendable (SpeechSynthesisConfiguration) -> any SpeechSynthesizer

        init(defaultModel: String, defaultVoice: String,
             make: @escaping @Sendable (SpeechSynthesisConfiguration) -> any SpeechSynthesizer) {
            self.defaultModel = defaultModel
            self.defaultVoice = defaultVoice
            self.make = make
        }
    }

    /// `nil` for a text-only vendor, which has no speech API to reach. Callers
    /// that already hold a read-aloud provider (`VoiceProvider.readAloudProviders`)
    /// never see it; the optional exists so no vendor can be handed a
    /// synthesizer that cannot work.
    public static func support(_ provider: VoiceProvider) -> Support? {
        switch provider {
        case .qwen:
            return Support(defaultModel: QwenSpeechSynthesizer.defaultModel,
                           defaultVoice: QwenSpeechSynthesizer.defaultVoice) {
                QwenSpeechSynthesizer(model: $0.effectiveModel, voice: $0.effectiveVoice,
                                      workspaceID: $0.qwenWorkspaceID, useIntl: $0.qwenUseIntl,
                                      language: $0.language)
            }
        case .openai:
            return Support(defaultModel: OpenAISpeechSynthesizer.defaultModel,
                           defaultVoice: OpenAISpeechSynthesizer.defaultVoice) {
                OpenAISpeechSynthesizer(model: $0.model, voice: $0.voice)
            }
        case .doubao:
            return Support(defaultModel: DoubaoSpeechSynthesizer.defaultModel,
                           defaultVoice: DoubaoSpeechSynthesizer.defaultVoice) {
                DoubaoSpeechSynthesizer(model: $0.effectiveModel, voice: $0.effectiveVoice, language: $0.language)
            }
        case .minimax:
            return Support(defaultModel: MiniMaxSpeechSynthesizer.defaultModel,
                           defaultVoice: MiniMaxSpeechSynthesizer.defaultVoice) {
                MiniMaxSpeechSynthesizer(model: $0.effectiveModel, voice: $0.effectiveVoice, language: $0.language)
            }
        case .gemini:
            return Support(defaultModel: GeminiSpeechSynthesizer.defaultModel,
                           defaultVoice: GeminiSpeechSynthesizer.defaultVoice) {
                GeminiSpeechSynthesizer(model: $0.model, voice: $0.voice)
            }
        case .edgeTTS:
            return Support(defaultModel: EdgeTTSSpeechSynthesizer.defaultModel,
                           defaultVoice: EdgeTTSSpeechSynthesizer.defaultVoice) {
                EdgeTTSSpeechSynthesizer(model: $0.effectiveModel, voice: $0.effectiveVoice)
            }
        case .grok:
            return Support(defaultModel: GrokSpeechSynthesizer.defaultModel, defaultVoice: GrokSpeechSynthesizer.defaultVoice) {
                GrokSpeechSynthesizer(voice: $0.voice, language: $0.language)
            }
        case .mimo:
            return Support(defaultModel: MiMoSpeechSynthesizer.defaultModel, defaultVoice: MiMoSpeechSynthesizer.defaultVoice) {
                MiMoSpeechSynthesizer(model: $0.effectiveModel, voice: $0.effectiveVoice)
            }
        case .deepseek:
            return nil
        }
    }

    /// Wrapped in `ChunkedSpeechSynthesizer`: a spoken summary runs to 900
    /// characters, while one vendor request stays short enough to answer
    /// inside its timeout (Qwen also truncates past about two minutes).
    public static func synthesizer(_ configuration: SpeechSynthesisConfiguration) -> (any SpeechSynthesizer)? {
        support(configuration.provider).map { ChunkedSpeechSynthesizer(base: $0.make(configuration), joinsWAV: configuration.provider == .gemini) }
    }
}
