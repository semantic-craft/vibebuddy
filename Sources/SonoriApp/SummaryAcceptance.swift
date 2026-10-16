import Foundation
import SonoriAudio
import SonoriCore

/// Opt-in live check (`--summary-acceptance qwen`): one fixed synthetic text to Qwen 3.8 (China)
/// using the stored Qwen voice key. Writes a JSON result to the temp directory; never logs the key
/// and never touches the inbox or saved summary settings.
@MainActor enum SummaryAcceptance {
    private static var ran = false
    static func run(model: AppModel) async {
        let arguments = ProcessInfo.processInfo.arguments
        guard !ran, let index = arguments.firstIndex(of: "--summary-acceptance"), arguments.indices.contains(index + 1),
              let provider = SummaryProvider(rawValue: arguments[index + 1]) else { return }
        ran = true
        var result: [String: Any] = ["provider": provider.rawValue, "label": provider.label, "endpoint": provider.endpoint,
                                     "model": provider.models.first ?? "", "startedAt": Date().ISO8601Format()]
        let started = Date()
        do {
            guard let shared = provider.sharedVoiceProvider.flatMap({ VoiceProvider(rawValue: $0) }),
                  let key = await model.voiceServices.storedKey(shared) else { throw TextProcessingFailure.missingKey }
            result["keySource"] = "Sonori 钥匙串 · \(shared.rawValue) 语音"
            var service = TextServiceSettings(); service.provider = provider; service.endpoint = provider.endpoint; service.model = provider.models[0]
            var reading = ReadingSettings(); reading.summary = true
            let text = "这是 Sonori 的摘要验收。代理修复了阵容顶部对齐，测试全部通过，等待用户确认截图。还有一处设置页截图待补。"
            let processed = try await ReportTextService().generate(text: text, reading: reading, service: service, key: key)
            result["status"] = "passed"; result["summary"] = processed.text
        } catch {
            result["status"] = "failed"; result["error"] = (error as? TextProcessingFailure)?.rawValue ?? String(describing: type(of: error))
        }
        result["latencySeconds"] = (Date().timeIntervalSince(started) * 10).rounded() / 10
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("sonori-summary-acceptance-\(ProcessInfo.processInfo.processIdentifier).json")
        if let data = try? JSONSerialization.data(withJSONObject: result, options: [.prettyPrinted, .sortedKeys]) { try? data.write(to: url) }
    }
}
