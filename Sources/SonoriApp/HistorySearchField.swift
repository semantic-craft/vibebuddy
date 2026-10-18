import AppKit
import SwiftUI

/// Toolbar popovers have their own native window. Claim its field editor only
/// after presentation; SwiftUI focus requests can precede that window's display.
struct HistorySearchField: NSViewRepresentable {
    @Binding var text: String
    func makeCoordinator() -> Coordinator { Coordinator(text: $text) }
    func makeNSView(context: Context) -> HistoryNativeSearchField {
        let field = HistoryNativeSearchField()
        field.placeholderString = "搜索说话者与回报"
        field.setAccessibilityLabel("搜索说话者与回报")
        field.setAccessibilityIdentifier(AXID.history("search"))
        field.sendsSearchStringImmediately = true
        field.delegate = context.coordinator
        return field
    }
    func updateNSView(_ field: HistoryNativeSearchField, context: Context) {
        context.coordinator.text = $text
        if field.stringValue != text { field.stringValue = text }
    }
    static func dismantleNSView(_ field: HistoryNativeSearchField, coordinator: Coordinator) { field.stopObserving() }
    final class Coordinator: NSObject, NSSearchFieldDelegate {
        var text: Binding<String>
        init(text: Binding<String>) { self.text = text }
        func controlTextDidChange(_ notification: Notification) {
            guard let field = notification.object as? NSSearchField else { return }
            text.wrappedValue = field.stringValue
        }
    }
}

@MainActor final class HistoryNativeSearchField: NSSearchField {
    private var presentationObserver: NSObjectProtocol?
    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        stopObserving()
        guard let window else { return }
        presentationObserver = NotificationCenter.default.addObserver(forName: NSWindow.didUpdateNotification, object: window, queue: .main) { [weak self] _ in
            MainActor.assumeIsolated { self?.focusWhenPresented() }
        }
        DispatchQueue.main.async { [weak self] in self?.focusWhenPresented() }
    }
    private func focusWhenPresented() {
        guard presentationObserver != nil, let window, window.isVisible,
              !isHiddenOrHasHiddenAncestor, NSApp.isActive else { return }
        window.makeKey()
        if window.makeFirstResponder(self) { stopObserving() }
    }
    func stopObserving() {
        if let presentationObserver { NotificationCenter.default.removeObserver(presentationObserver) }
        presentationObserver = nil
    }
}
