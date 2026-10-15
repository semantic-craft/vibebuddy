import XCTest
@testable import SonoriCore

final class ZCodeClientKeyTests: XCTestCase {
    func legacy(_ providers: [String: Any]) throws -> Data {
        try JSONSerialization.data(withJSONObject: ["provider": providers])
    }
    func provider(_ host: String = "open.bigmodel.cn", key: String = "fixture-key", enabled: Bool = true) -> [String: Any] {
        ["enabled": enabled, "options": ["baseURL": "https://\(host)/api/anthropic", "apiKey": key]]
    }
    func testRegionAndEnabledSelection() throws {
        let data = try legacy(["cn": provider(), "intl": provider("api.z.ai", key: "intl"), "off": provider(key: "off", enabled: false)])
        XCTAssertEqual(try ZCodeClientKey.parse(data, modern: false, region: .bigmodel), "fixture-key")
        XCTAssertEqual(try ZCodeClientKey.parse(data, modern: false, region: .zai), "intl")
    }
    func testUnknownAndSpoofedHostsNeverSupplyKey() throws {
        for host in ["open.bigmodel.cn.evil.test", "evil.test", "api.z.ai", "user@open.bigmodel.cn"] {
            XCTAssertThrowsError(try ZCodeClientKey.parse(legacy(["x": provider(host)]), modern: false, region: .bigmodel))
        }
    }
    func testAmbiguityAndInvalidKeyFailWithoutLeaking() throws {
        XCTAssertThrowsError(try ZCodeClientKey.parse(legacy(["a": provider(), "b": provider(key: "another")]), modern: false, region: .bigmodel)) {
            XCTAssertEqual($0 as? ZCodeClientKey.Failure, .ambiguous)
            XCTAssertFalse(String(describing: $0).contains("another"))
        }
        for key in ["", "a\r\nb"] {
            XCTAssertThrowsError(try ZCodeClientKey.parse(legacy(["a": provider(key: key)]), modern: false, region: .bigmodel))
        }
    }
    func testModernAndNoLegacyResurrection() throws {
        let home = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        let root = home.appendingPathComponent(".zcode/v2")
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: home) }
        try legacy(["a": provider()]).write(to: root.appendingPathComponent("config.json"))
        XCTAssertEqual(try ZCodeClientKey.read(home: home, region: .bigmodel), "fixture-key")
        let modern: [String: Any] = ["schemaVersion": 1, "config": ["providerConfigRules": ["providerRules": [["config": ["access": ["type": "api-key", "apiKey": "modern"], "api": ["baseUrl": "https://open.bigmodel.cn/api/anthropic"]]]]]]]
        try JSONSerialization.data(withJSONObject: modern).write(to: root.appendingPathComponent("provider_config.json"))
        XCTAssertEqual(try ZCodeClientKey.read(home: home, region: .bigmodel), "modern")
        try Data(#"{"schemaVersion":1,"config":{"providerConfigRules":{"providerRules":[]}}}"#.utf8).write(to: root.appendingPathComponent("provider_config.json"))
        XCTAssertThrowsError(try ZCodeClientKey.read(home: home, region: .bigmodel))
    }
    func testMalformedAndOversize() {
        for data in [Data("private bad json".utf8), Data(repeating: 32, count: 1_048_577)] {
            XCTAssertThrowsError(try ZCodeClientKey.parse(data, modern: false, region: .bigmodel)) {
                XCTAssertEqual($0 as? ZCodeClientKey.Failure, .invalidConfiguration)
            }
        }
    }
}
