import XCTest
import CryptoKit
@testable import SonoriCore

final class ZCodeLoginQuotaTests: XCTestCase, @unchecked Sendable {
    let secret = "fixture-secret"
    func encrypt(_ text: String) throws -> String {
        let box = try AES.GCM.seal(Data(text.utf8), using: SymmetricKey(data: SHA256.hash(data: Data(secret.utf8))))
        func b64(_ d: Data) -> String { d.base64EncodedString().replacingOccurrences(of: "+", with: "-").replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: "") }
        return "enc:v1:" + [b64(Data(box.nonce)), b64(box.tag), b64(box.ciphertext)].joined(separator: ".")
    }
    func store(identity: String = "account-a", scopeIdentity: String = "account-a", origin: String = "https://bigmodel.cn", selection: String = "non-team") throws -> Data {
        let scope: [Any] = [origin, "bigmodel", scopeIdentity, NSNull(), 1, selection]
        let suffix = String(data: try JSONSerialization.data(withJSONObject: scope), encoding: .utf8)!.addingPercentEncoding(withAllowedCharacters: .alphanumerics)!
        return try JSONSerialization.data(withJSONObject: [
            "oauth:bigmodel:access_token": encrypt("login-token"),
            "account-provider:account:bigmodel-individual-coding-plan:identity": encrypt(identity),
            "project-key-location:v1:" + suffix: encrypt(#"{"organizationId":"org/a","projectId":"project","apiKeyId":"id"}"#),
            "unrelated": "enc:v1:invalid-unrelated-secret"
        ])
    }
    func testEncryptedCurrentAccountAndNoUnrelatedDecryption() throws {
        let login = try ZCodeLoginQuota.parse(store(), region: .bigmodel, secret: secret)
        XCTAssertEqual(login.token, "login-token")
        let request = ZCodeLoginQuota.tokenRequest(login)
        XCTAssertEqual(request.httpMethod, "POST")
        XCTAssertEqual(request.url?.host, "bigmodel.cn")
        XCTAssertTrue(request.url!.absoluteString.contains("org%2Fa"))
        XCTAssertTrue(request.url!.path.hasSuffix("/access_tokens"))
        XCTAssertEqual(request.value(forHTTPHeaderField: "Authorization"), "Bearer login-token")
    }
    func testWrongAccountRegionAndProjectCannotBeReused() throws {
        for data in [try store(scopeIdentity: "old-account"), try store(origin: "https://evil.test"), try store(selection: "default")] {
            XCTAssertThrowsError(try ZCodeLoginQuota.parse(data, region: .bigmodel, secret: secret))
        }
        XCTAssertThrowsError(try ZCodeLoginQuota.parse(store(), region: .zai, secret: secret))
        XCTAssertThrowsError(try ZCodeLoginQuota.parse(store(), region: .bigmodel, secret: "wrong")) {
            XCTAssertEqual($0 as? ZCodeLoginQuota.Failure, .invalidStore)
        }
    }
    func tokenData(expiry: Double = Date().timeIntervalSince1970 + 3600, enabled: Bool = true) throws -> Data {
        try JSONSerialization.data(withJSONObject: ["code":200,"data":["enable":enabled,"accessToken":"short-token","tokenType":"Bearer","expiresIn":3600,"expiresAt":expiry]])
    }
    func testUpstreamExpiryUsesSecondsAndRejectsExpiredOrDisabled() throws {
        XCTAssertEqual(try ZCodeLoginQuota.parseToken(tokenData()), "short-token")
        XCTAssertThrowsError(try ZCodeLoginQuota.parseToken(tokenData(expiry: 1)))
        XCTAssertThrowsError(try ZCodeLoginQuota.parseToken(tokenData(enabled: false)))
    }
    func testFullExchangeAndQuotaUseDifferentTokens() async throws {
        let login = try ZCodeLoginQuota.parse(store(), region: .bigmodel, secret: secret)
        let token = try tokenData()
        let readings = try await ZCodeLoginQuota.fetch(region: .bigmodel, load: { login }, send: { request in
            if request.url?.host == "bigmodel.cn" {
                XCTAssertEqual(request.value(forHTTPHeaderField: "Authorization"), "Bearer login-token")
                return token
            }
            XCTAssertEqual(request.url?.host, "open.bigmodel.cn")
            XCTAssertEqual(request.httpMethod, "GET")
            XCTAssertEqual(request.value(forHTTPHeaderField: "Authorization"), "short-token")
            return Data(#"{"success":true,"code":200,"data":{"limits":[{"type":"TOKENS_LIMIT","unit":3,"number":5,"percentage":56},{"type":"TOKENS_LIMIT","unit":6,"number":1,"percentage":26}]}}"#.utf8)
        })
        XCTAssertEqual(readings.map(\.remainingPct), [44,74])
    }
    func testExchangeErrorDoesNotReachQuotaOrLeakResponse() async throws {
        let login = try ZCodeLoginQuota.parse(store(), region: .bigmodel, secret: secret)
        do {
            _ = try await ZCodeLoginQuota.fetch(region: .bigmodel, load: { login }, send: { request in
                XCTAssertEqual(request.url?.host, "bigmodel.cn")
                return Data("private-token-in-malformed-response".utf8)
            })
            XCTFail("Invalid response must fail")
        } catch {
            XCTAssertEqual(error as? ZCodeLoginQuota.Failure, .requestFailed)
            XCTAssertFalse(String(describing: error).contains("private-token"))
        }
    }
    func testLogoutDuringExchangeDiscardsResult() async throws {
        let login = try ZCodeLoginQuota.parse(store(), region: .bigmodel, secret: secret)
        let token = try tokenData()
        let state = LoginState(login)
        do {
            _ = try await ZCodeLoginQuota.fetch(region: .bigmodel, load: { try state.load() }, send: { _ in state.logout(); return token })
            XCTFail("Logged-out result must not be accepted")
        } catch { XCTAssertEqual(error as? ZCodeLoginQuota.Failure, .loginChanged) }
    }
}
private final class LoginState: @unchecked Sendable {
    let lock = NSLock()
    var value: ZCodeLoginQuota.Login?
    init(_ value: ZCodeLoginQuota.Login) { self.value = value }
    func logout() { lock.lock(); defer { lock.unlock() }; value = nil }
    func load() throws -> ZCodeLoginQuota.Login {
        lock.lock(); defer { lock.unlock() }
        guard let value else { throw ZCodeLoginQuota.Failure.loginRequired }; return value
    }
}
