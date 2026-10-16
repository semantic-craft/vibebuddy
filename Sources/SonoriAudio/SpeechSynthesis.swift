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
    /// The persona layered on the voice. `.standard` sends no instruction, so
    /// the request is byte-for-byte what it was before styles existed.
    public let style: VoiceStyle

    public init(provider: VoiceProvider, model: String, voice: String,
                qwenWorkspaceID: String? = nil, qwenUseIntl: Bool = false,
                language: VoiceLanguage = .english, style: VoiceStyle = .standard) {
        self.provider = provider
        self.model = model
        self.voice = voice
        self.qwenWorkspaceID = qwenWorkspaceID
        self.qwenUseIntl = qwenUseIntl
        self.language = language
        self.style = style
    }

    /// The persona each synthesizer frames in its own vendor's words.
    var persona: VoicePersona? { style.persona(language) }
    /// The style's own voice when it has one (VibeBuddy parity): the persona
    /// lives mostly in the voice, so it outranks the assigned voice. Standard
    /// keeps the explicitly assigned agent voice.
    public var styledVoice: StyledVoice? { style.voice(for: provider, language: language, qwenUseIntl: qwenUseIntl) }
    public var effectiveVoice: String { styledVoice?.voice ?? voice }
    public var effectiveModel: String {
        styledVoice?.model
            ?? VoiceCatalog.voices(.readAloud, provider).first { $0.id == voice }?.requiredModel
            ?? model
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
    /// The keychain refused access to the stored credential (ACL or user denial).
    case keychainDenied
    /// The keychain never answered within the read budget (#156: a SecurityAgent
    /// prompt that never comes on screen must not freeze the caller).
    case keychainTimedOut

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
        /// Whether a delivery style changes this vendor's audio. The UI offers
        /// the style control only where it does.
        public let supportsStyle: Bool
        let make: @Sendable (SpeechSynthesisConfiguration) -> any SpeechSynthesizer

        init(defaultModel: String, defaultVoice: String, supportsStyle: Bool = true,
             make: @escaping @Sendable (SpeechSynthesisConfiguration) -> any SpeechSynthesizer) {
            self.defaultModel = defaultModel
            self.defaultVoice = defaultVoice
            self.supportsStyle = supportsStyle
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
                                      persona: $0.persona, language: $0.language)
            }
        case .openai:
            return Support(defaultModel: OpenAISpeechSynthesizer.defaultModel,
                           defaultVoice: OpenAISpeechSynthesizer.defaultVoice) {
                OpenAISpeechSynthesizer(model: $0.model, voice: $0.voice, persona: $0.persona)
            }
        case .doubao:
            return Support(defaultModel: DoubaoSpeechSynthesizer.defaultModel,
                           defaultVoice: DoubaoSpeechSynthesizer.defaultVoice) {
                DoubaoSpeechSynthesizer(model: $0.effectiveModel, voice: $0.effectiveVoice, persona: $0.persona, language: $0.language)
            }
        case .minimax:
            return Support(defaultModel: MiniMaxSpeechSynthesizer.defaultModel,
                           defaultVoice: MiniMaxSpeechSynthesizer.defaultVoice) {
                MiniMaxSpeechSynthesizer(model: $0.effectiveModel, voice: $0.effectiveVoice, style: $0.style, language: $0.language)
            }
        case .gemini:
            return Support(defaultModel: GeminiSpeechSynthesizer.defaultModel,
                           defaultVoice: GeminiSpeechSynthesizer.defaultVoice) {
                GeminiSpeechSynthesizer(model: $0.model, voice: $0.voice, persona: $0.persona)
            }
        case .edgeTTS:
            return Support(defaultModel: EdgeTTSSpeechSynthesizer.defaultModel,
                           defaultVoice: EdgeTTSSpeechSynthesizer.defaultVoice) {
                let prosody = $0.style.prosody
                return EdgeTTSSpeechSynthesizer(model: $0.effectiveModel, voice: $0.effectiveVoice, rate: prosody.edgeRate, pitch: prosody.edgePitch)
            }
        case .grok:
            return Support(defaultModel: GrokSpeechSynthesizer.defaultModel, defaultVoice: GrokSpeechSynthesizer.defaultVoice) {
                GrokSpeechSynthesizer(voice: $0.voice, language: $0.language, speed: $0.style.prosody.speed)
            }
        case .mimo:
            return Support(defaultModel: MiMoSpeechSynthesizer.defaultModel, defaultVoice: MiMoSpeechSynthesizer.defaultVoice) {
                MiMoSpeechSynthesizer(model: $0.effectiveModel, voice: $0.effectiveVoice)
            }
        case .deepseek:
            return nil
        }
    }

    public static func supportsStyle(_ provider: VoiceProvider) -> Bool {
        support(provider)?.supportsStyle == true
    }

    /// Wrapped in `ChunkedSpeechSynthesizer`: a spoken summary runs to 900
    /// characters, while one vendor request stays short enough to answer
    /// inside its timeout (Qwen also truncates past about two minutes).
    public static func synthesizer(_ configuration: SpeechSynthesisConfiguration) -> (any SpeechSynthesizer)? {
        support(configuration.provider).map { ChunkedSpeechSynthesizer(base: $0.make(configuration), joinsWAV: configuration.provider == .gemini) }
    }
}
