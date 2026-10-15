import Foundation
import CryptoKit

/// ZCode's current personal Coding Plan login flow. Never creates keys or changes its store.
public enum ZCodeLoginQuota {
    public enum Failure: Error { case loginRequired, projectUnavailable, invalidStore, loginChanged, requestFailed }
    struct Login: Equatable {
        let token: String
        let identity: String
        let organization: String
        let project: String
        let keyID: String
        let origin: String
    }

    static func decrypt(_ value: String, secret: String) throws -> String {
        guard value.hasPrefix("enc:v1:") else { return value }
        let parts = value.dropFirst(7).split(separator: ".", omittingEmptySubsequences: false)
        func decode(_ value: Substring) throws -> Data {
            var s = String(value).replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/")
            s += String(repeating: "=", count: (4 - s.count % 4) % 4)
            guard let data = Data(base64Encoded: s) else { throw Failure.invalidStore }
            return data
        }
        do {
            guard parts.count == 3 else { throw Failure.invalidStore }
            let iv = try decode(parts[0]), tag = try decode(parts[1]), ciphertext = try decode(parts[2])
            guard iv.count == 12, tag.count == 16 else { throw Failure.invalidStore }
            let box = try AES.GCM.SealedBox(nonce: AES.GCM.Nonce(data: iv), ciphertext: ciphertext, tag: tag)
            let data = try AES.GCM.open(box, using: SymmetricKey(data: SHA256.hash(data: Data(secret.utf8))))
            guard let value = String(data: data, encoding: .utf8) else { throw Failure.invalidStore }
            return value
        } catch { throw Failure.invalidStore }
    }

    static func parse(_ data: Data, region: ZCodeQuotaRegion, secret: String) throws -> Login {
        guard data.count <= 1_048_576,
              let store = (try? JSONSerialization.jsonObject(with: data)) as? [String: String] else { throw Failure.invalidStore }
        let family = region.rawValue
        let provider = "account:\(family)-individual-coding-plan"
        guard let encryptedToken = store["oauth:\(family):access_token"],
              let encryptedIdentity = store["account-provider:\(provider):identity"] else { throw Failure.loginRequired }
        let token = try decrypt(encryptedToken, secret: secret).trimmingCharacters(in: .whitespacesAndNewlines)
        let identity = try decrypt(encryptedIdentity, secret: secret).trimmingCharacters(in: .whitespacesAndNewlines)
        guard !token.isEmpty, !identity.isEmpty,
              !token.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains) else { throw Failure.loginRequired }
        let origin = region == .bigmodel ? "https://bigmodel.cn" : "https://api.z.ai"
        var candidates: [Login] = []
        let prefix = "project-key-location:v1:"
        for (key, encrypted) in store where key.hasPrefix(prefix) {
            guard let decoded = String(key.dropFirst(prefix.count)).removingPercentEncoding,
                  let scope = (try? JSONSerialization.jsonObject(with: Data(decoded.utf8))) as? [Any], scope.count == 6,
                  scope[0] as? String == origin, scope[1] as? String == family,
                  scope[2] as? String == identity, scope[3] is NSNull,
                  scope[4] as? Int == 1, scope[5] as? String == "non-team" else { continue }
            let plain = try decrypt(encrypted, secret: secret)
            guard let location = (try? JSONSerialization.jsonObject(with: Data(plain.utf8))) as? [String: String],
                  let org = location["organizationId"], !org.isEmpty,
                  let project = location["projectId"], !project.isEmpty,
                  let id = location["apiKeyId"], !id.isEmpty else { throw Failure.invalidStore }
            candidates.append(Login(token: token, identity: identity, organization: org, project: project, keyID: id, origin: origin))
        }
        guard candidates.count == 1, let login = candidates.first else { throw Failure.projectUnavailable }
        return login
    }

    static func read(home: URL, region: ZCodeQuotaRegion) throws -> Login {
        let url = home.appendingPathComponent(".zcode/v2/credentials.json")
        guard let handle = try? FileHandle(forReadingFrom: url) else { throw Failure.loginRequired }
        defer { try? handle.close() }
        guard let data = try? handle.read(upToCount: 1_048_577) else { throw Failure.invalidStore }
        let configured = ProcessInfo.processInfo.environment["ZCODE_CREDENTIAL_SECRET"]
        let secret = configured.flatMap { $0.isEmpty ? nil : $0 } ?? "zcode-credential-fallback:darwin:\(home.path):\(NSUserName())"
        return try parse(data, region: region, secret: secret)
    }

    static func tokenRequest(_ login: Login) -> URLRequest {
        let allowed = CharacterSet.alphanumerics.union(CharacterSet(charactersIn: "-._~"))
        func segment(_ value: String) -> String { value.addingPercentEncoding(withAllowedCharacters: allowed)! }
        let path = "/api/biz/v1/organization/\(segment(login.organization))/projects/\(segment(login.project))/api_keys/\(segment(login.keyID))/access_tokens"
        var request = URLRequest(url: URL(string: login.origin + path)!, timeoutInterval: 15)
        request.httpMethod = "POST"
        let token = login.token.hasPrefix("Bearer ") ? String(login.token.dropFirst(7)) : login.token
        request.setValue("Bearer " + token, forHTTPHeaderField: "Authorization")
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        // Version of the upstream contract verified for this adapter.
        request.httpBody = Data(#"{"clientType":"zcode","clientVersion":"3.15.3"}"#.utf8)
        return request
    }

    static func parseToken(_ data: Data, now: Date = .now) throws -> String {
        guard data.count <= 128 * 1024, let root = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
              ["0", "200"].contains(String(describing: root["code"] ?? "")),
              let body = root["data"] as? [String: Any], body["enable"] as? Bool != false,
              body["tokenType"] as? String == "Bearer", let ttl = body["expiresIn"] as? Double, ttl > 0,
              let expiry = body["expiresAt"] as? Double, expiry.isFinite, ttl.isFinite, expiry > now.timeIntervalSince1970,
              let token = body["accessToken"] as? String, !token.isEmpty,
              !token.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains) else { throw Failure.requestFailed }
        return token
    }

    public static func fetch(home: URL, region: ZCodeQuotaRegion, session: URLSession) async throws -> [QuotaReading] {
        try await fetch(region: region, load: { try read(home: home, region: region) }, send: { request in
            let (bytes, response) = try await session.bytes(for: request)
            guard let response = response as? HTTPURLResponse, response.statusCode == 200 else { throw Failure.requestFailed }
            var data = Data()
            for try await byte in bytes {
                guard data.count < 512 * 1024 else { throw Failure.requestFailed }
                data.append(byte)
            }
            return data
        })
    }

    static func fetch(region: ZCodeQuotaRegion, load: @Sendable () throws -> Login,
                      send: @Sendable (URLRequest) async throws -> Data) async throws -> [QuotaReading] {
        let login = try load()
        do {
            let token = try parseToken(await send(tokenRequest(login)))
            guard (try? load()) == login else { throw Failure.loginChanged }
            try Task.checkCancellation()
            let data = try await send(ZCodeQuota.request(region: region, key: token))
            let readings = try ZCodeQuota.parse(data, region: region, now: .now)
            guard (try? load()) == login else { throw Failure.loginChanged }
            try Task.checkCancellation()
            return readings
        } catch let failure as Failure { throw failure }
        catch is CancellationError { throw CancellationError() }
        catch { throw Failure.requestFailed }
    }
}
