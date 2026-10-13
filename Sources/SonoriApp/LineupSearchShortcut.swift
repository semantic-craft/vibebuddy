import AppKit
import SwiftUI

/// Scene commands can stay disabled after a programmatic window switch.
/// Keep Cmd-F scoped to the lineup; menu and keyboard use the same search action.
struct LineupSearchShortcut: NSViewRepresentable {
    let search: () -> Void
    func makeNSView(context: Context) -> LineupSearchShortcutView { LineupSearchShortcutView() }
    func updateNSView(_ view: LineupSearchShortcutView, context: Context) { view.search = search }
    static func dismantleNSView(_ view: LineupSearchShortcutView, coordinator: ()) { view.stop() }
}
@MainActor final class LineupSearchShortcutView: NSView {
    var search: () -> Void = {}
    private var monitor: Any?
    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        stop()
        guard window != nil else { return }
        monitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
            guard Thread.isMainThread else { return event }
            let handled = MainActor.assumeIsolated {
                self?.handle(event, keyWindow: NSApp.keyWindow) ?? false
            }
            return handled ? nil : event
        }
    }
    func handle(_ event: NSEvent, keyWindow: NSWindow?) -> Bool {
        guard let window, window === keyWindow, window.attachedSheet == nil,
              Self.matches(event) else { return false }
        search()
        return true
    }
    static func matches(_ event: NSEvent) -> Bool {
        event.type == .keyDown && event.keyCode == 3 &&
            event.modifierFlags.intersection([.command, .shift, .control, .option]) == .command
    }
    func stop() {
        if let monitor { NSEvent.removeMonitor(monitor); self.monitor = nil }
    }
}
