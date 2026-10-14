import Foundation

/// One primary attempt, then one Gemini attempt only after an eligible Qwen error.
/// Manual providers and custom endpoints retain their selected destination.
public enum SummaryRouting {
    public static func generate(service: TextServiceSettings,
        operation: @Sendable (TextServiceSettings) async throws -> ProcessedText) async throws -> ProcessedText {
        try Task.checkCancellation()
        do {
            let result = try await operation(service)
            try Task.checkCancellation()
            return result
        }
        catch {
            try Task.checkCancellation()
            if error is CancellationError || (error as? URLError)?.code == .cancelled { throw CancellationError() }
            guard service.provider == .qwen, service.endpoint == SummaryProvider.qwen.endpoint,
                  service.geminiFallback != false,
                  let failure = error as? TextProcessingFailure,
                  [.network, .rejected, .missingKey, .invalidOutput, .languageMismatch].contains(failure) else { throw error }
            var backup = TextServiceSettings()
            backup.id = geminiCredentialID; backup.provider = .gemini
            backup.endpoint = SummaryProvider.gemini.endpoint; backup.model = SummaryProvider.gemini.models[0]
            do {
                var result = try await operation(backup)
                try Task.checkCancellation()
                result.fallbackReason = "千问失败（\(failure.message)），本次已使用 Gemini。"
                return result
            } catch {
                try Task.checkCancellation()
                if error is CancellationError || (error as? URLError)?.code == .cancelled { throw CancellationError() }
                throw TextProcessingFailure.fallbackFailed
            }
        }
    }
    public static let geminiCredentialID = UUID(uuidString: "DC63C538-1777-41E8-BFC6-606553C670CE")!
}
