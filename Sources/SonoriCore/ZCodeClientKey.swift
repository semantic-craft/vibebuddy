import Foundation

/// Reads only explicit API-key providers. Account/OAuth credentials are not Coding Plan keys.
public enum ZCodeClientKey {
    public enum Failure: Error { case unavailable, invalidConfiguration, ambiguous }

    public static func read(home: URL, region: ZCodeQuotaRegion) throws -> String {
        let root = home.appendingPathComponent(".zcode/v2")
        let modern = root.appendingPathComponent("provider_config.json")
        // The migrated configuration is authoritative; never revive a removed legacy provider.
        let isModern = FileManager.default.fileExists(atPath: modern.path)
        let url = isModern ? modern : root.appendingPathComponent("config.json")
        guard let handle = try? FileHandle(forReadingFrom: url) else { throw Failure.unavailable }
        defer { try? handle.close() }
        guard let data = try? handle.read(upToCount: 1_048_577), data.count <= 1_048_576 else {
            throw Failure.invalidConfiguration
        }
        return try parse(data, modern: isModern, region: region)
    }

    public static func parse(_ data: Data, modern: Bool, region: ZCodeQuotaRegion) throws -> String {
        guard data.count <= 1_048_576,
              let root = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else {
            throw Failure.invalidConfiguration
        }
        var candidates: [(String?, String?)] = []
        if modern {
            guard root["schemaVersion"] as? Int == 1,
                  let config = root["config"] as? [String: Any],
                  let rules = config["providerConfigRules"] as? [String: Any],
                  let providers = rules["providerRules"] as? [[String: Any]] else { throw Failure.invalidConfiguration }
            for p in providers where p["enabled"] as? Bool != false {
                guard let c = p["config"] as? [String: Any],
                      let access = c["access"] as? [String: Any], access["type"] as? String == "api-key",
                      let api = c["api"] as? [String: Any] else { continue }
                candidates.append((api["baseUrl"] as? String, access["apiKey"] as? String))
            }
        } else {
            guard let providers = root["provider"] as? [String: [String: Any]] else { throw Failure.invalidConfiguration }
            for p in providers.values where p["enabled"] as? Bool == true {
                guard let options = p["options"] as? [String: Any] else { continue }
                candidates.append((options["baseURL"] as? String, options["apiKey"] as? String))
            }
        }
        var keys = Set<String>()
        for (base, value) in candidates {
            guard let base, let url = URLComponents(string: base), url.scheme == "https",
                  url.host == region.endpoint.host, url.user == nil, url.password == nil,
                  url.port == nil || url.port == 443,
                  let value else { continue }
            let key = value.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !key.isEmpty, !key.unicodeScalars.contains(where: { CharacterSet.controlCharacters.contains($0) }) else { continue }
            keys.insert(key)
        }
        guard !keys.isEmpty else { throw Failure.unavailable }
        guard keys.count == 1 else { throw Failure.ambiguous }
        return keys.first!
    }
}
