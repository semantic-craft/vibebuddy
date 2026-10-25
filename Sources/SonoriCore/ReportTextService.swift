import Foundation
import NaturalLanguage
import SonoriAudio

/// Text processing at CompletionSummary's evidence-only boundary.
/// Only report plus bounded first-user context; no source IDs, other history, tools or cookies.
/// A Japanese summary outside its language/length bounds gets one bounded correction.
public struct ReportTextService: Sendable {
    public static let shared = ReportTextService()
    /// One session per text endpoint and key, reused across reports (#142).
    public static let pool = ProviderSessionPool {
        let config = URLSessionConfiguration.ephemeral
        config.urlCache = nil; config.httpCookieStorage = nil; config.urlCredentialStorage = nil
        config.httpShouldSetCookies = false
        config.timeoutIntervalForRequest = 30; config.timeoutIntervalForResource = 35
        return URLSession(configuration: config)
    }
    private let session: URLSession?
    private let pool: ProviderSessionPool
    /// An explicit `session` (tests, fixtures) is used for every request; otherwise the pool.
    public init(session: URLSession? = nil, pool: ProviderSessionPool = ReportTextService.pool) {
        self.session = session
        self.pool = pool
    }
    public func generate(text: String, reading: ReadingSettings, service: TextServiceSettings, key: String, requirementContext: String? = nil) async throws -> ProcessedText {
        let request = try Self.request(text: text, reading: reading, service: service, key: key, requirementContext: requirementContext)
        let id = ReportTextCache.fingerprint(["report-editor-v7", service.provider?.rawValue ?? "custom", text, reading.summary ? "summary" : "translation", reading.language.rawValue,
            service.id.uuidString, service.endpoint, service.model, key, requirementContext ?? "",
            reading.contentStyle.style.rawValue, reading.contentStyle.customPrompt, reading.styleWording ?? ""])
        return try await ReportTextCache.shared.value(for: id, cacheFailures: false) {
            let data = try await self.fetch(request)
            do {
                return try Self.decode(data, reading: reading, model: service.model)
            } catch let failure as TextProcessingFailure where reading.summary && reading.language == .ja
                && (failure == .languageMismatch || failure == .invalidOutput) {
                // Only repair language/length/brief sentence count: first validate the envelope and plain text
                // under the translation input bound. Tools, refusals and malformed output
                // still fail immediately. Never resend source history or persona (#353).
                var plainText = reading; plainText.language = .original; plainText.summary = false
                let summary = try Self.decode(data, reading: plainText, model: service.model).text
                try Task.checkCancellation()
                var translation = reading; translation.summary = false; translation.styleWording = nil
                let prompt = ReportEditorPrompt.japaneseCorrection(style: reading.contentStyle.style)
                let repair = try Self.makeRequest(text: summary, reading: translation, service: service, key: key, requirementContext: nil, prompt: prompt)
                let repaired = try await self.fetch(repair)
                // Reapply the original summary length, format and language gates. A second
                // mismatch propagates normally; no recursive retry and no invalid cache entry.
                return try Self.decode(repaired, reading: reading, model: service.model)
            }
        }
    }
    private func fetch(_ request: URLRequest) async throws -> Data {
        do {
            let session = self.session ?? pool.session(for: request)
            let (bytes, response) = try await session.bytes(for: request, delegate: NoRedirect())
            guard let response = response as? HTTPURLResponse, (200..<300).contains(response.statusCode) else { throw TextProcessingFailure.rejected }
            var data = Data()
            for try await byte in bytes {
                guard data.count < 256_000 else { throw TextProcessingFailure.invalidOutput }
                data.append(byte)
            }
            try Task.checkCancellation()
            return data
        } catch let failure as TextProcessingFailure { throw failure }
        catch is CancellationError { throw CancellationError() }
        catch {
            try Task.checkCancellation()
            if (error as? URLError)?.code == .cancelled { throw CancellationError() }
            throw TextProcessingFailure.network
        }
    }
    public static func request(text: String, reading: ReadingSettings, service: TextServiceSettings, key: String, requirementContext: String? = nil) throws -> URLRequest {
        try makeRequest(text: text, reading: reading, service: service, key: key, requirementContext: requirementContext,
                        prompt: ReportEditorPrompt.instructions(reading))
    }
    private static func makeRequest(text: String, reading: ReadingSettings, service: TextServiceSettings, key: String,
                                    requirementContext: String?, prompt: String) throws -> URLRequest {
        let url = try service.validatedURL()
        guard !key.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { throw TextProcessingFailure.missingKey }
        guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty, text.count <= 12_000 else { throw TextProcessingFailure.inputTooLong }
        var request = URLRequest(url: url, timeoutInterval: 30)
        request.httpMethod = "POST"; request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.setValue("Bearer " + key, forHTTPHeaderField: "Authorization")
        guard reading.contentStyle.isValid else { throw TextProcessingFailure.configuration }
        var material = ["finalText": text]
        if reading.summary, reading.contentStyle.style == .custom { material["expressionPreference"] = reading.contentStyle.customPrompt }
        if reading.summary, let context = RequirementContext.bounded(requirementContext) { material["taskContext"] = context }
        let user = String(decoding: try JSONSerialization.data(withJSONObject: material, options: .sortedKeys), as: UTF8.self)
        let messages = [["role": "system", "content": prompt], ["role": "user", "content": user]]
        var body: [String: Any] = ["model":service.model, "stream":false, "messages":messages]
        // Provider extras only for the provider's own endpoint, never for a custom URL.
        if let provider = service.provider, service.endpoint == provider.endpoint {
            body.merge(provider.extraBody) { current, _ in current }
        }
        request.httpBody = try JSONSerialization.data(withJSONObject: body)
        return request
    }
    public static func decode(_ data: Data, reading: ReadingSettings, model: String) throws -> ProcessedText {
        guard let root = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let choices = root["choices"] as? [[String: Any]], choices.count == 1,
              let choice = choices.first, choice["finish_reason"] as? String == "stop",
              let message = choice["message"] as? [String: Any], message["role"] as? String == "assistant",
              absent(message["tool_calls"]), absent(message["function_call"]), absent(message["refusal"]),
              let raw = message["content"] as? String else { throw TextProcessingFailure.invalidOutput }
        let text = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty, text.count <= (reading.summary ? ReportEditorPrompt.summaryLimit(for: text, style: reading.contentStyle.style, language: reading.language) : 11800) else { throw TextProcessingFailure.invalidOutput }
        guard !text.contains("`"), !text.contains("**"),
              text.range(of: #"(?m)^\s*(?:#{1,6}\s|[-*+]\s|\d+[.)]\s|>)|\[[^\]\n]+\]\([^)]+\)"#, options: .regularExpression) == nil else { throw TextProcessingFailure.invalidOutput }
        if reading.summary && reading.language == .ja && reading.contentStyle.style == .concise {
            let tokenizer = NLTokenizer(unit: .sentence)
            tokenizer.setLanguage(.japanese)
            tokenizer.string = text
            guard tokenizer.tokens(for: text.startIndex..<text.endIndex).count <= 3 else {
                throw TextProcessingFailure.invalidOutput
            }
        }
        if reading.language != .original {
            guard TextLanguageCheck.accepts(text, language: reading.language) else { throw TextProcessingFailure.languageMismatch }
        }
        return ProcessedText(text: text, settings: reading, model: model)
    }
    private static func absent(_ value: Any?) -> Bool { value == nil || value is NSNull }
    private final class NoRedirect: NSObject, URLSessionTaskDelegate {
        func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
                        newRequest request: URLRequest, completionHandler: @escaping @Sendable (URLRequest?) -> Void) { completionHandler(nil) }
    }
}
