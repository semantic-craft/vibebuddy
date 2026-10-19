import Foundation

public struct EdgeTTSSpeechSynthesizer: SpeechSynthesizer, Sendable {
    public static let defaultModel = "edge-neural"
    public static let defaultVoice = "zh-CN-XiaoxiaoNeural"
    public static let defaultOutputFormat = "audio-24khz-48kbitrate-mono-mp3"
    public static let defaultUserAgent = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/127.0.0.0 Safari/537.36 Edg/127.0.0.0"

    public typealias HTTPPostHandler = @Sendable (URL, [String: String], Data) async throws -> Data

    public let model: String
    public let voice: String
    public let outputFormat: String
    public let rate: String
    public let pitch: String
    public let volume: String
    private let tokenStore: EdgeTTSTokenStore
    private let postHandler: HTTPPostHandler

    public static let sharedTokenStore = EdgeTTSTokenStore {
        let traceId = UUID().uuidString.replacingOccurrences(of: "-", with: "").lowercased()
        let signature = try EdgeTTSSignature.generateHeader(date: Date(), traceId: traceId)
        guard let url = URL(string: EdgeTTSSignature.defaultEndpointURL) else {
            throw SpeechSynthesisFailure.configuration
        }

        let headers: [String: String] = [
            "Accept-Language": "zh-Hans",
            "X-ClientVersion": "4.0.530a 5fe1dc6c",
            "X-UserId": "0f04d16a175c411e",
            "X-HomeGeographicRegion": "zh-Hans-CN",
            "X-ClientTraceId": traceId,
            "X-MT-Signature": signature,
            "User-Agent": defaultUserAgent,
            "Content-Type": "application/json; charset=utf-8"
        ]

        let responseData = try await SpeechSynthesisHTTP.postRaw(url, headers: headers, body: Data())
        guard let json = try? JSONSerialization.jsonObject(with: responseData) as? [String: Any],
              let region = json["r"] as? String,
              let token = json["t"] as? String else {
            throw SpeechSynthesisFailure.transport
        }

        let expiresAt = decodeJwtExpiry(token) ?? Date().addingTimeInterval(600)
        return EdgeTTSTokenStore.EndpointInfo(region: region, token: token, expiresAt: expiresAt)
    }

    public init(
        model: String = defaultModel,
        voice: String = defaultVoice,
        outputFormat: String = defaultOutputFormat,
        rate: String = "+0%",
        pitch: String = "+0Hz",
        volume: String = "+0%",
        tokenStore: EdgeTTSTokenStore = sharedTokenStore,
        postHandler: HTTPPostHandler? = nil
    ) {
        self.model = model.isEmpty ? Self.defaultModel : model
        self.voice = voice.isEmpty ? Self.defaultVoice : voice
        self.outputFormat = outputFormat
        self.rate = rate
        self.pitch = pitch
        self.volume = volume
        self.tokenStore = tokenStore
        self.postHandler = postHandler ?? { url, headers, body in
            try await SpeechSynthesisHTTP.postRaw(url, headers: headers, body: body)
        }
    }

    public func synthesize(_ text: String, apiKey: String) async throws -> Data {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { throw SpeechSynthesisFailure.configuration }

        let ssml = try EdgeTTSSSML.build(
            text: trimmed,
            voice: voice,
            rate: rate,
            pitch: pitch,
            volume: volume
        )
        guard let ssmlData = ssml.data(using: .utf8) else {
            throw SpeechSynthesisFailure.configuration
        }

        // A rejected token (expired early, revoked) is refreshed and the request sent once
        // more, as edge-tts retries once after a 403; a second rejection is final.
        do {
            return try await post(ssmlData)
        } catch SpeechSynthesisFailure.rejected {
            try Task.checkCancellation()
            return try await post(ssmlData)
        }
    }

    private func post(_ ssmlData: Data) async throws -> Data {
        let endpointInfo = try await tokenStore.token()
        guard let url = URL(string: "https://\(endpointInfo.region).tts.speech.microsoft.com/cognitiveservices/v1") else {
            throw SpeechSynthesisFailure.configuration
        }

        let headers: [String: String] = [
            "Authorization": endpointInfo.token,
            "Content-Type": "application/ssml+xml",
            "User-Agent": Self.defaultUserAgent,
            "X-Microsoft-OutputFormat": outputFormat
        ]

        do {
            return try await postHandler(url, headers, ssmlData)
        } catch let failure as SpeechSynthesisFailure {
            if failure == .rejected {
                await tokenStore.invalidate(token: endpointInfo.token)
            }
            throw failure
        } catch {
            throw SpeechSynthesisFailure.transport
        }
    }

    public static func decodeJwtExpiry(_ token: String) -> Date? {
        let parts = token.components(separatedBy: ".")
        guard parts.count >= 2 else { return nil }
        var base64 = parts[1].replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/")
        while base64.count % 4 != 0 { base64.append("=") }
        guard let data = Data(base64Encoded: base64),
              let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let exp = json["exp"] as? TimeInterval else { return nil }
        return Date(timeIntervalSince1970: exp)
    }
}
