import Foundation
import CoreFoundation

public enum ZCodeQuotaRegion: String, CaseIterable, Sendable {
    case bigmodel, zai
    public var label: String { self == .bigmodel ? "智谱（中国区）" : "Z.ai（国际区）" }
    public var endpoint: URL {
        URL(string: "https://\(self == .bigmodel ? "open.bigmodel.cn" : "api.z.ai")/api/monitor/usage/quota/limit")!
    }
    public var credentialID: UUID {
        UUID(uuidString: self == .bigmodel ? "3967E745-B557-4971-95A2-6B04CE651A10" : "3967E745-B557-4971-95A2-6B04CE651A11")!
    }
}

public enum ZCodeQuotaFailure: Error { case invalidResponse, rejected }

/// Coding Plan quotas, not token usage or ZCode OAuth plan balances.
public enum ZCodeQuota {
    public static func request(region: ZCodeQuotaRegion, key: String) -> URLRequest {
        var request = URLRequest(url: region.endpoint, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 15)
        request.setValue(key, forHTTPHeaderField: "Authorization") // Upstream explicitly requires no Bearer prefix.
        request.setValue("application/json", forHTTPHeaderField: "Accept")
        return request
    }
    public static func parse(_ data: Data, region: ZCodeQuotaRegion, now: Date) throws -> [QuotaReading] {
        guard data.count <= 512 * 1024,
              let root = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              root["success"] as? Bool != false,
              (root["code"] == nil || root["code"] is NSNull || root["code"] as? Int == 200 || root["code"] as? Int == 0),
              let body = root["data"] as? [String: Any], let limits = body["limits"] as? [[String: Any]] else {
            throw ZCodeQuotaFailure.invalidResponse
        }
        return ["5h", "weekly"].map { window in
            let matches = limits.filter {
                $0["type"] as? String == "TOKENS_LIMIT" && (window == "5h"
                    ? ($0["unit"] as? Int == 3 && $0["number"] as? Int == 5) : $0["unit"] as? Int == 6)
            }
            let item = matches.count == 1 ? matches.first : nil
            let number = item?["percentage"] as? NSNumber
            let used = number.flatMap { CFGetTypeID($0) == CFBooleanGetTypeID() ? nil : $0.doubleValue }
            let valid = used.map { $0.isFinite && (0...100).contains($0) } ?? false
            let reset = (item?["nextResetTime"] as? NSNumber)?.doubleValue
            let date = reset.flatMap { $0.isFinite && $0 > 0 ? Date(timeIntervalSince1970: $0 / 1000) : nil }
            // Expired snapshots must never trigger an old low-quota announcement.
            let remaining = valid && (date == nil || date! > now) ? used.map { 100 - $0 } : nil
            return QuotaReading(provider: "zcode", account: region.rawValue + ":" + window,
                                remainingPct: remaining, resetsAt: date, readAt: now)
        }
    }
    public static func fetch(region: ZCodeQuotaRegion, key: String, session: URLSession, now: Date = .now) async throws -> [QuotaReading] {
        let (bytes, response) = try await session.bytes(for: request(region: region, key: key))
        guard let http = response as? HTTPURLResponse, http.statusCode == 200 else { throw ZCodeQuotaFailure.rejected }
        var data = Data()
        for try await byte in bytes {
            guard data.count < 512 * 1024 else { throw ZCodeQuotaFailure.invalidResponse }
            data.append(byte)
        }
        return try parse(data, region: region, now: now)
    }
}
