import Foundation

public enum CindyHook {
    public static let source = "cindy"
    private struct Payload: Decodable {
        let version: Int
        let session_id: String
        let delivery_id: String
        let text: String
        let timestamp: String
    }
    public static func decode(_ data: Data) throws -> HookCompletion {
        let value = try JSONDecoder().decode(Payload.self, from: data)
        func valid(_ text: String, limit: Int) -> Bool {
            !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && text.utf8.count <= limit
        }
        guard value.version == 1, valid(value.session_id, limit: 512), valid(value.delivery_id, limit: 1024),
              valid(value.text, limit: 256 * 1024), let date = HookPayload.date(value.timestamp) else { throw HookFailure.invalid }
        return HookCompletion(source: source, session: value.session_id, nativeID: "delivery:" + value.delivery_id,
                              text: value.text, occurredAt: date)
    }
}
