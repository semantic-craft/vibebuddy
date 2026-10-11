import Foundation
import CryptoKit

public enum EdgeTTSSignatureFailure: Error, Sendable, Equatable {
    case invalidSecret
    case invalidURL
}

public enum EdgeTTSSignature: Sendable {
    public static let defaultEndpointURL = "https://dev.microsofttranslator.com/apps/endpoint?api-version=1.0"
    public static let defaultAppID = "MSTranslatorAndroidApp"
    public static let defaultSecretBase64 = "oik6PdDdMnOXemTbwvMn9de/h9lFnfBaCWbGMMZqqoSaQaqUOqjVGm5NqsmjcBI1x+sS9ugjB55HEJWRiFXYFw=="

    public static func formatDate(_ date: Date) -> String {
        let formatter = DateFormatter()
        formatter.locale = Locale(identifier: "en_US_POSIX")
        formatter.timeZone = TimeZone(secondsFromGMT: 0)
        formatter.dateFormat = "EEE, dd MMM yyyy HH:mm:ss"
        return formatter.string(from: date).lowercased() + " GMT"
    }

    public static func rfc3986Encode(_ string: String) -> String {
        var allowed = CharacterSet.alphanumerics
        allowed.insert(charactersIn: "-_.~")
        return string.addingPercentEncoding(withAllowedCharacters: allowed) ?? string
    }

    public static func generateHeader(
        endpointURL: String = defaultEndpointURL,
        appId: String = defaultAppID,
        secretBase64: String = defaultSecretBase64,
        date: Date = Date(),
        traceId: String = UUID().uuidString.replacingOccurrences(of: "-", with: "").lowercased()
    ) throws -> String {
        guard let keyData = Data(base64Encoded: secretBase64) else {
            throw EdgeTTSSignatureFailure.invalidSecret
        }

        let urlParts = endpointURL.components(separatedBy: "://")
        guard urlParts.count >= 2, let strippedURL = urlParts.dropFirst().first else {
            throw EdgeTTSSignatureFailure.invalidURL
        }

        let encodedURL = rfc3986Encode(strippedURL)
        let formattedDate = formatDate(date)
        let normalizedTraceId = traceId.replacingOccurrences(of: "-", with: "").lowercased()

        let payload = "\(appId)\(encodedURL)\(formattedDate)\(normalizedTraceId)".lowercased()

        let key = SymmetricKey(data: keyData)
        let hmac = HMAC<SHA256>.authenticationCode(for: Data(payload.utf8), using: key)
        let signatureBase64 = Data(hmac).base64EncodedString()

        return "\(appId)::\(signatureBase64)::\(formattedDate)::\(normalizedTraceId)"
    }
}
