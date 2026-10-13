import AppKit
import SwiftUI

/// A toolbar owns a separate hosting tree; use its native field editor for Cmd-F.
struct ToolbarSearchField: NSViewRepresentable {
    @Binding var text: String
    let focusRequest: Int
    func makeCoordinator() -> Coordinator { Coordinator(text: $text) }
    func makeNSView(context: Context) -> NSSearchField {
        let field = NSSearchField()
        field.placeholderString = "搜索说话者或音色"
        field.setAccessibilityLabel("搜索说话者或音色")
        field.setAccessibilityIdentifier(AXID.lineup("search"))
        field.delegate = context.coordinator
        field.sendsSearchStringImmediately = true
        return field
    }
    func updateNSView(_ field: NSSearchField, context: Context) {
        context.coordinator.text = $text
        if field.stringValue != text { field.stringValue = text }
        if focusRequest != context.coordinator.focusRequest, let window = field.window {
            context.coordinator.focusRequest = focusRequest
            window.makeFirstResponder(field)
        }
    }
    final class Coordinator: NSObject, NSSearchFieldDelegate {
        var text: Binding<String>
        var focusRequest = 0
        init(text: Binding<String>) { self.text = text }
        func controlTextDidChange(_ notification: Notification) {
            guard let field = notification.object as? NSSearchField else { return }
            text.wrappedValue = field.stringValue
        }
    }
}
