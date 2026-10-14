import XCTest
import SonoriCore
@testable import SonoriApp

@MainActor final class LiveChainAcceptanceTests: XCTestCase {
    func testReportPathNeedsValue() {
        XCTAssertEqual(LiveChainAcceptance.reportPath(["x", "--live-chain-acceptance", "/tmp/r.txt"]), "/tmp/r.txt")
        XCTAssertNil(LiveChainAcceptance.reportPath(["x", "--live-chain-acceptance"]))
        XCTAssertNil(LiveChainAcceptance.reportPath(["x"]))
    }
    func testErrorTypeNamesFailureWithoutDetails() {
        XCTAssertEqual(LiveChainAcceptance.errorType(TextProcessingFailure.rejected), "rejected")
        XCTAssertEqual(LiveChainAcceptance.errorType(TextProcessingFailure.missingKey), "missingKey")
    }
}

@MainActor final class LiveChainFallbackTests: XCTestCase {
    func testInjectedQwenFailureHandsOffToGemini() async throws {
        let calls = RoutedCalls()
        let r = try await LiveChainAcceptance.routedSummary("回报", qwenKey: "q", geminiKey: "g", injectQwenFailure: true) { _, s, key in
            await calls.add("\(s.provider!.rawValue):\(key)"); return "摘要"
        }
        XCTAssertEqual(r.provider, "gemini")
        XCTAssertNotNil(r.fallbackReason)
        let seen = await calls.list
        XCTAssertEqual(seen, ["gemini:g"])
    }
    func testWithoutInjectionQwenServesAndGeminiIsNotCalled() async throws {
        let calls = RoutedCalls()
        let r = try await LiveChainAcceptance.routedSummary("回报", qwenKey: "q", geminiKey: "g", injectQwenFailure: false) { _, s, key in
            await calls.add("\(s.provider!.rawValue):\(key)"); return "摘要"
        }
        XCTAssertEqual(r.provider, "qwen")
        XCTAssertNil(r.fallbackReason)
        let seen = await calls.list
        XCTAssertEqual(seen, ["qwen:q"])
    }
}

actor RoutedCalls { var list: [String] = []; func add(_ s: String) { list.append(s) } }
