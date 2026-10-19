import XCTest
import SwiftUI
@testable import SonoriApp
@testable import SonoriCore

@MainActor final class LineupSidebarLayoutTests: XCTestCase {
    /// Rightmost column holding visible ink, so we can compare where the count ends.
    private func inkRightEdge<V: View>(_ view: V, width: CGFloat) throws -> Int {
        let renderer = ImageRenderer(content: view.frame(width: width).environment(\.colorScheme, .light))
        renderer.scale = 1
        let image = try XCTUnwrap(renderer.cgImage)
        let ctx = try XCTUnwrap(CGContext(data: nil, width: image.width, height: image.height, bitsPerComponent: 8, bytesPerRow: image.width * 4, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
        ctx.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
        let px = try XCTUnwrap(ctx.data).assumingMemoryBound(to: UInt8.self)
        var edge = -1
        for y in 0..<image.height { for x in 0..<image.width where px[(y * image.width + x) * 4 + 3] > 40 { edge = max(edge, x) } }
        return edge
    }
    func testSidebarCountsShareOneRightEdgeWithOrWithoutRowActions() throws {
        func row(actions: [SonoriRowAction]) -> some View {
            SonoriActionRow(identifier: "t", title: "t", activate: {}, actions: actions, listSelection: true) {
                SidebarEntry(mark: BrandMark(path: nil, symbol: "person.2.fill", tint: .accentColor), title: "全部", count: 19) { Text("所有平台") }
            }
        }
        let plain = try inkRightEdge(row(actions: []), width: 268)
        let withAction = try inkRightEdge(row(actions: [SonoriRowAction(id: "s", title: "设置", symbol: "info.circle") {}]), width: 268)
        XCTAssertGreaterThan(plain, 200, "count sits at the trailing edge")
        XCTAssertEqual(plain, withAction, accuracy: 1, "hidden hover actions must not push the count inward")
    }
    func testRowSubtitleIsNewestReportOfSpeaker() throws {
        let root = FileManager.default.temporaryDirectory.appendingPathComponent("SonoriSubtitle-\(UUID())")
        defer { try? FileManager.default.removeItem(at: root) }
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
        let store = try InboxStore(url: root.appendingPathComponent("inbox.json"))
        let a = AgentIdentity(source: "codex", accountScope: "fixture", stableAgentID: "a")
        try store.save(AgentProfile(id: a, name: "a", voice: store.defaultVoice))
        let model = AppModel(store: store, startMonitoring: false)
        XCTAssertNil(model.latestReportSubtitle(.platformSpeaker("codex")))
        try store.receive(Report(nativeID: "r", agent: a, text: "修好了侧栏\n细节", occurredAt: .now), historical: true)
        XCTAssertEqual(model.latestReportSubtitle(.platformSpeaker("codex")), "修好了侧栏")
        XCTAssertEqual(model.latestReportSubtitle(a), "修好了侧栏")
    }

    /// Sidebar setup card: counts linked platforms, leaves out ones the user switched off
    /// (so it can disappear), and points at the first platform still needing a step.
    func testSetupProgressSkipsTurnedOffPlatformsAndHidesWhenDone() throws {
        let info = PlatformInfo.info(for:)
        let progress = try XCTUnwrap(LineupSetupProgress([
            (info("codex"), .connected(failed: 0)), (info("claude-code"), .awaitingOptIn),
            (info("grok-build"), .turnedOff), (info("cursor"), .pending)]))
        XCTAssertEqual(progress.linked, 1)
        XCTAssertEqual(progress.total, 3, "a platform the user turned off is not a pending step")
        XCTAssertEqual(progress.next.platform.source, "claude-code")
        XCTAssertEqual(progress.nextStep, "下一步：在设置里启用 Claude Code")
        XCTAssertNil(LineupSetupProgress([(info("codex"), .unlinked(delivered: true)), (info("claude-code"), .hookReceived),
                                          (info("cursor"), .connected(failed: 2)), (info("grok-build"), .turnedOff)]),
                     "the card hides once every counted platform has delivered, even with all its sessions ended")
        XCTAssertEqual(LineupSetupProgress([(info("codex"), .unlinked(delivered: false))])?.nextStep, "下一步：连接 Codex")
    }
}
