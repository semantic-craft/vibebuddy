import AppKit

@MainActor
func label(_ text: String, _ size: CGFloat = 13, _ weight: NSFont.Weight = .regular,
           color: NSColor = .labelColor, lines: Int = 1, id: String? = nil) -> NSTextField {
    let field = lines == 1 ? NSTextField(labelWithString: text) : NSTextField(wrappingLabelWithString: text)
    field.font = .systemFont(ofSize: size, weight: weight)
    field.textColor = color
    field.maximumNumberOfLines = lines
    field.lineBreakMode = lines == 1 ? .byTruncatingTail : .byWordWrapping
    field.setContentCompressionResistancePriority(.defaultHigh, for: .horizontal)
    field.setContentCompressionResistancePriority(.required, for: .vertical)
    if let id { field.setAccessibilityIdentifier(id) }
    return field
}

@MainActor
func detail(_ text: String, lines: Int = 0, id: String? = nil) -> NSTextField {
    label(text, color: .secondaryLabelColor, lines: lines, id: id)
}

@MainActor
func heading(_ title: String, _ size: CGFloat = 16) -> NSTextField {
    label(title, size, .semibold)
}

@MainActor
func symbol(_ name: String, color: NSColor = .secondaryLabelColor, size: CGFloat = 16) -> NSImageView {
    let icon = NSImageView()
    icon.image = NSImage(systemSymbolName: name, accessibilityDescription: nil)
    icon.symbolConfiguration = .init(pointSize: size, weight: .regular)
    icon.contentTintColor = color
    icon.setAccessibilityElement(false)
    return icon.sized(width: size + 4, height: size + 4)
}

final class ActionButton: NSButton {
    var handler: (ActionButton) -> Void = { _ in }

    init(_ text: String, id: String? = nil) {
        super.init(frame: .zero)
        title = text
        bezelStyle = .rounded
        target = self
        action = #selector(pressed)
        setContentHuggingPriority(.defaultHigh, for: .horizontal)
        setContentCompressionResistancePriority(.defaultHigh, for: .horizontal)
        if let id { setAccessibilityIdentifier(id) }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    var usesContentSize = false
    override var intrinsicContentSize: NSSize {
        usesContentSize ? NSSize(width: NSView.noIntrinsicMetric, height: NSView.noIntrinsicMetric) : super.intrinsicContentSize
    }

    @objc private func pressed() { handler(self) }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    // A composed row is a single button, including its decorative subviews.
    override func hitTest(_ point: NSPoint) -> NSView? {
        super.hitTest(point) == nil ? nil : self
    }
}

@MainActor
func button(_ text: String, _ id: String? = nil, enabled: Bool = true,
            action: @escaping () -> Void) -> ActionButton {
    let control = ActionButton(text, id: id)
    control.isEnabled = enabled
    control.handler = { _ in action() }
    return control
}

@MainActor
func iconButton(_ name: String, _ title: String, _ id: String? = nil,
                action: @escaping () -> Void) -> ActionButton {
    let control = button("", id, action: action)
    control.image = NSImage(systemSymbolName: name, accessibilityDescription: title)
    control.isBordered = false
    control.imagePosition = .imageOnly
    control.setAccessibilityLabel(title)
    control.toolTip = title
    return control.sized(width: 28, height: 28)
}

@MainActor
func rowButton(_ content: NSView, _ title: String, _ id: String? = nil, selected: Bool? = nil,
               action: @escaping () -> Void) -> ActionButton {
    let control = button("", id, action: action)
    control.isBordered = false
    control.bezelStyle = .toolbar
    control.setAccessibilityLabel(title)
    control.usesContentSize = true
    control.pin(content)
    control.heightAnchor.constraint(greaterThanOrEqualToConstant: 28).isActive = true
    if let selected {
        control.setAccessibilityValue(selected ? "已选中" : "未选中")
        control.setAccessibilitySelected(selected)
    }
    return control
}

@MainActor
func chip(_ text: String, _ id: String?, selected: Bool, action: @escaping () -> Void) -> ActionButton {
    ChipControl(text, id, selected: selected, action: action).button
}

@MainActor
struct ChipControl {
    let button: ActionButton
    private let textLabel: NSTextField
    private let content: SurfaceStack

    init(_ text: String, _ id: String?, selected: Bool, action: @escaping () -> Void) {
        textLabel = label(text, 12)
        textLabel.alignment = .center
        textLabel.setContentCompressionResistancePriority(.init(900), for: .horizontal)
        content = column([textLabel], inset: 6)
        button = rowButton(content, text, id, action: action)
        update(selected: selected)
    }

    func update(selected: Bool) {
        textLabel.font = .systemFont(ofSize: 12, weight: selected ? .semibold : .regular)
        textLabel.textColor = selected ? .controlAccentColor : .labelColor
        content.decorate(selected ? NSColor.controlAccentColor.withAlphaComponent(0.15)
                                  : NSColor.labelColor.withAlphaComponent(0.06), radius: 9)
        button.setAccessibilityValue(selected ? "已选中" : "未选中")
        button.setAccessibilitySelected(selected)
    }
}

@MainActor
func toggle(_ text: String, _ value: Bool, _ id: String? = nil, enabled: Bool = true,
            changed: @escaping (Bool) -> Void) -> ActionButton {
    let control = ActionButton(text, id: id)
    control.setButtonType(.switch)
    control.state = value ? .on : .off
    control.isEnabled = enabled
    control.handler = { changed($0.state == .on) }
    return control
}

private final class Segments: NSSegmentedControl {
    var changed: (Int) -> Void = { _ in }
    @objc func selectValue() { changed(selectedSegment) }
}

@MainActor
func segments<Value: Equatable>(_ title: String, _ options: [Value], _ current: Value, _ id: String?,
                                titleFor: (Value) -> String, changed: @escaping (Value) -> Void) -> NSSegmentedControl {
    let picker = Segments(labels: options.map(titleFor), trackingMode: .selectOne, target: nil, action: nil)
    picker.segmentDistribution = .fillEqually
    picker.selectedSegment = options.firstIndex(of: current) ?? -1
    picker.setAccessibilityLabel(title)
    if let id { picker.setAccessibilityIdentifier(id) }
    picker.changed = { if options.indices.contains($0) { changed(options[$0]) } }
    picker.target = picker
    picker.action = #selector(Segments.selectValue)
    return picker
}

private final class ChoiceMenu: NSPopUpButton {
    var changed: (Int) -> Void = { _ in }
    @objc func selectValue() { changed(indexOfSelectedItem) }
}

@MainActor
func choices<Value: Equatable>(_ title: String, _ options: [Value], _ current: Value, _ id: String? = nil,
                               titleFor: (Value) -> String, changed: @escaping (Value) -> Void) -> NSView {
    row([label(title), choiceMenu(title, options, current, id, titleFor: titleFor, changed: changed)])
}

@MainActor
func choiceMenu<Value: Equatable>(_ title: String, _ options: [Value], _ current: Value, _ id: String?,
                                  titleFor: (Value) -> String, changed: @escaping (Value) -> Void) -> NSPopUpButton {
    let menu = ChoiceMenu(frame: .zero, pullsDown: false)
    menu.addItems(withTitles: options.map(titleFor))
    menu.selectItem(at: options.firstIndex(of: current) ?? -1)
    menu.setAccessibilityLabel(title)
    if let id { menu.setAccessibilityIdentifier(id) }
    menu.changed = { if options.indices.contains($0) { changed(options[$0]) } }
    menu.target = menu
    menu.action = #selector(ChoiceMenu.selectValue)
    return menu
}
