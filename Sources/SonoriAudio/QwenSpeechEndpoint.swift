import Foundation

enum QwenSpeechEndpoint {
    static func endpoint(model: String, workspaceID: String?, useIntl: Bool) -> URL? {
        guard isIdentifier(model, extra: "._-") else { return nil }
        let host: String
        if let workspaceID {
            guard isIdentifier(workspaceID, extra: "-") else { return nil }
            host = "\(workspaceID).\(useIntl ? "ap-southeast-1" : "cn-beijing").maas.aliyuncs.com"
        } else {
            host = useIntl ? "dashscope-intl.aliyuncs.com" : "dashscope.aliyuncs.com"
        }
        return URL(string: "wss://\(host)/api-ws/v1/realtime?model=\(model)")
    }

    /// Non-empty ASCII letters/digits plus `extra` punctuation only.
    private static func isIdentifier(_ s: String, extra: String) -> Bool {
        !s.isEmpty && s.unicodeScalars.allSatisfy { c in
            c.isASCII && (CharacterSet.alphanumerics.contains(c) || extra.unicodeScalars.contains(c))
        }
    }

}
