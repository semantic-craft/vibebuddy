import XCTest
@testable import SonoriCore

final class ZCodeQuotaTests: XCTestCase {
    let now = Date(timeIntervalSince1970: 1_800_000_000)
    func parse(_ limits: String, success: String = "\"code\":200") throws -> [QuotaReading] {
        try ZCodeQuota.parse(Data("{\(success),\"data\":{\"limits\":\(limits)}}".utf8), region: .bigmodel, now: now)
    }
    func testWindowsUsePercentageNotTokenCountersAndKeepOwnReset() throws {
        let values = try parse(#"[{"type":"TOKENS_LIMIT","unit":3,"number":5,"percentage":95,"currentValue":1,"remaining":999,"nextResetTime":1800000100000},{"type":"TOKENS_LIMIT","unit":6,"percentage":25,"nextResetTime":1800500000000},{"type":"TIME_LIMIT","unit":5,"number":1,"percentage":100}]"#)
        XCTAssertEqual(values.map(\.remainingPct), [5, 75])
        XCTAssertEqual(values[0].resetsAt, now.addingTimeInterval(100))
        XCTAssertEqual(values[1].resetsAt, now.addingTimeInterval(500000))
        var tracker = QuotaAlertTracker()
        XCTAssertEqual(tracker.evaluate(values, enabled: true).count, 1)
        XCTAssertTrue(tracker.evaluate(values, enabled: true).isEmpty)
        XCTAssertTrue(QuotaAlertTracker.message(values[0]).contains("五小时"))
    }
    func testUnknownInvalidExpiredAndAmbiguousRemainUnknown() throws {
        for limits in ["[]", #"[{"type":"TOKENS_LIMIT","unit":3,"number":5,"percentage":true}]"#, #"[{"type":"TOKENS_LIMIT","unit":3,"number":5}]"#,
                       #"[{"type":"TOKENS_LIMIT","unit":3,"number":5,"percentage":101}]"#,
                       #"[{"type":"TOKENS_LIMIT","unit":3,"number":5,"percentage":99,"nextResetTime":1799999999000}]"#,
                       #"[{"type":"TOKENS_LIMIT","unit":6,"percentage":95},{"type":"TOKENS_LIMIT","unit":6,"percentage":25}]"#] {
            let values = try parse(limits)
            XCTAssertTrue(values.allSatisfy { $0.remainingPct == nil })
            var tracker = QuotaAlertTracker(); XCTAssertTrue(tracker.evaluate(values, enabled: true).isEmpty)
        }
        XCTAssertThrowsError(try parse("[]", success: "\"code\":401"))
        XCTAssertThrowsError(try parse("[]", success: "\"code\":0,\"success\":false"))
        XCTAssertEqual(try parse("[]", success: "\"success\":true").count, 2)
    }
    func testRegionalRequestsUseRawKeyAndDistinctCredentialIdentity() {
        for region in ZCodeQuotaRegion.allCases {
            let request = ZCodeQuota.request(region: region, key: "synthetic-fixture-key")
            XCTAssertEqual(request.value(forHTTPHeaderField: "Authorization"), "synthetic-fixture-key")
            XCTAssertEqual(request.url?.path, "/api/monitor/usage/quota/limit")
            XCTAssertEqual(request.httpMethod, "GET")
            XCTAssertEqual(request.url?.scheme, "https")
        }
        XCTAssertEqual(ZCodeQuotaRegion.bigmodel.endpoint.host, "open.bigmodel.cn")
        XCTAssertEqual(ZCodeQuotaRegion.zai.endpoint.host, "api.z.ai")
        XCTAssertNotEqual(ZCodeQuotaRegion.bigmodel.credentialID, ZCodeQuotaRegion.zai.credentialID)
    }
    func testNewWindowRearmsAcrossRestartWithoutRecoverySample() throws {
        var tracker = QuotaAlertTracker()
        var low = QuotaReading(provider: "zcode", account: "bigmodel:5h", remainingPct: 5,
                               resetsAt: now.addingTimeInterval(100), readAt: now)
        XCTAssertEqual(tracker.evaluate([low], enabled: true).count, 1)
        tracker = try JSONDecoder().decode(QuotaAlertTracker.self, from: JSONEncoder().encode(tracker))
        low.resetsAt = now.addingTimeInterval(18100)
        XCTAssertEqual(tracker.evaluate([low], enabled: true).count, 1)
        XCTAssertTrue(tracker.evaluate([low], enabled: true).isEmpty)
        _ = try JSONDecoder().decode(QuotaAlertTracker.self, from: Data(#"{"alerted":[]}"#.utf8))
    }
    func testIndependentWindowsRearmAndUnknownNeverResetsAlert() {
        var tracker = QuotaAlertTracker()
        let low = QuotaReading(provider: "zcode", account: "bigmodel:5h", remainingPct: 5, readAt: now)
        XCTAssertTrue(tracker.evaluate([low], enabled: false).isEmpty)
        XCTAssertEqual(tracker.evaluate([low], enabled: true).count, 1)
        var unknown = low; unknown.remainingPct = nil
        XCTAssertTrue(tracker.evaluate([unknown, low], enabled: true).isEmpty)
        var recovered = low; recovered.remainingPct = 50
        XCTAssertTrue(tracker.evaluate([recovered], enabled: true).isEmpty)
        XCTAssertEqual(tracker.evaluate([low], enabled: true).count, 1)
        var weekly = low; weekly.account = "bigmodel:weekly"
        XCTAssertEqual(tracker.evaluate([weekly], enabled: true).count, 1)
        tracker.reset(provider: "zcode")
        XCTAssertEqual(tracker.evaluate([weekly, low], enabled: true).count, 2)
    }
}

private final class QuotaFixtureProtocol: URLProtocol, @unchecked Sendable {
    override class func canInit(with request: URLRequest) -> Bool { true }
    override class func canonicalRequest(for request: URLRequest) -> URLRequest { request }
    override func startLoading() {
        let rejected = request.value(forHTTPHeaderField: "Authorization") == "rejected-fixture"
        let body = Data(#"{"code":0,"data":{"limits":[{"type":"TOKENS_LIMIT","unit":3,"number":5,"percentage":94},{"type":"TOKENS_LIMIT","unit":6,"percentage":40}]}}"#.utf8)
        client?.urlProtocol(self, didReceive: HTTPURLResponse(url: request.url!, statusCode: rejected ? 401 : 200, httpVersion: nil, headerFields: [:])!, cacheStoragePolicy: .notAllowed)
        client?.urlProtocol(self, didLoad: body); client?.urlProtocolDidFinishLoading(self)
    }
    override func stopLoading() {}
}
extension ZCodeQuotaTests {
    func testHTTPClientWithCredentialFreeResponsesAndAuthenticationFailure() async throws {
        let config = URLSessionConfiguration.ephemeral; config.protocolClasses = [QuotaFixtureProtocol.self]
        let session = URLSession(configuration: config)
        defer { session.invalidateAndCancel() }
        let readings = try await ZCodeQuota.fetch(region: .bigmodel, key: "synthetic-fixture", session: session, now: now)
        XCTAssertEqual(readings.map(\.remainingPct), [6, 60])
        do {
            _ = try await ZCodeQuota.fetch(region: .zai, key: "rejected-fixture", session: session, now: now)
            XCTFail("401 must not produce zero or cached quota")
        } catch ZCodeQuotaFailure.rejected { }
    }
}
