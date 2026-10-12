import AppKit
import SwiftUI

@MainActor enum M6SmokeAcceptance {
    static func identifiers(_ root: Any) -> Set<String> {
        guard let element = root as? NSObject else { return [] }
        var result = Set<String>()
        let identifier = NSSelectorFromString("accessibilityIdentifier")
        if element.responds(to: identifier), let id = element.perform(identifier)?.takeUnretainedValue() as? String { result.insert(id) }
        let children = NSSelectorFromString("accessibilityChildren")
        if element.responds(to: children), let values = element.perform(children)?.takeUnretainedValue() as? [Any] {
            for child in values { result.formUnion(identifiers(child)) }
        }
        return result
    }
    static func run(model: AppModel) async -> [String: Bool] {
        var checks: [String: Bool] = [:]
        ShellPreferences.shared.panel = .summary
        try? await Task.sleep(for: .milliseconds(400))
        let settings = ShellWindowOpener.window(id: "sonori-settings")
        checks["summaryPanelTitle"] = settings?.title == SettingsPanel.summary.title
        checks["summaryProviderControl"] = settings.map { identifiers($0).contains("summary-provider") } ?? false
        let lineup = ShellWindowOpener.window(id: "lineup")
        let lineupIDs = lineup.map(identifiers) ?? []
        checks["lineupSegmentedToolbar"] = lineupIDs.contains("lineup-tabs")
        checks["lineupDepartmentToolbar"] = lineupIDs.contains("lineup-add-department")
        let panel = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 340, height: 520), styleMask: [.titled], backing: .buffered, defer: false)
        panel.isReleasedWhenClosed = false
        panel.contentView = NSHostingView(rootView: MenuBarPanel(model: model, store: model.store, player: model.player))
        panel.orderFront(nil)
        try? await Task.sleep(for: .milliseconds(300))
        checks["menuPanelPlaybackControls"] = Set(["panel-pause", "panel-skip", "panel-quiet", "panel-more"]).isSubset(of: identifiers(panel))
        panel.close()
        return checks
    }
}
