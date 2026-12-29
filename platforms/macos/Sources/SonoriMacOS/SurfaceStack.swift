import AppKit
import Observation

/// Shared AppKit layout for form sections and rows. Kept children stay in the
/// hierarchy so an active field editor or tracking slider survives a patch.
public class SurfaceStack: NSStackView {
    private var fillColor: NSColor?
    private var borderColor: NSColor?

    init(_ axis: NSUserInterfaceLayoutOrientation = .vertical, gap: CGFloat = 8,
         inset: CGFloat = 0, fill: NSColor? = nil, radius: CGFloat = 0) {
        super.init(frame: .zero)
        orientation = axis
        spacing = gap
        edgeInsets = NSEdgeInsets(top: inset, left: inset, bottom: inset, right: inset)
        distribution = .fill
        setHuggingPriority(.init(1), for: .horizontal)
        alignment = axis == .vertical ? .leading : .centerY
        if let fill { decorate(fill, radius: radius) }
    }

    @available(*, unavailable)
    required public init?(coder: NSCoder) { fatalError() }

    public override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    public override var mouseDownCanMoveWindow: Bool { false }

    func decorate(_ color: NSColor, radius: CGFloat = 8, border: NSColor? = nil) {
        fillColor = color
        borderColor = border
        wantsLayer = true
        layer?.cornerRadius = radius
        layer?.cornerCurve = .continuous
        layer?.borderWidth = border == nil ? 0 : 1
        refreshColors()
    }

    public override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        refreshColors()
    }

    private func refreshColors() {
        guard let fillColor else { return }
        effectiveAppearance.performAsCurrentDrawingAppearance {
            layer?.backgroundColor = fillColor.cgColor
            layer?.borderColor = borderColor?.cgColor
        }
    }

    func setContent(_ views: [NSView]) {
        let focus = window?.firstResponder as? NSView
        let kept = Set(views.map(ObjectIdentifier.init))
        for old in arrangedSubviews where !kept.contains(ObjectIdentifier(old)) {
            removeArrangedSubview(old)
            old.removeFromSuperview()
        }
        for (index, child) in views.enumerated() {
            if arrangedSubviews.indices.contains(index), arrangedSubviews[index] === child { continue }
            let isNew = child.superview !== self
            child.translatesAutoresizingMaskIntoConstraints = false
            insertArrangedSubview(child, at: index)
            if isNew && orientation == .vertical {
                child.widthAnchor.constraint(equalTo: widthAnchor, constant: -edgeInsets.left - edgeInsets.right).isActive = true
            }
        }
        if let focus, let window, window.firstResponder !== focus, focus.isDescendant(of: self) {
            window.makeFirstResponder(focus)
        }
    }

    /// Read only the stores for this region. Observation fires on willSet,
    /// so render the completed patch once, on the next main-actor turn.
    final func observe<Value: Equatable & Sendable>(_ store: SurfaceStore<Value>, update: @escaping @MainActor @Sendable (Value) -> Void) {
        let next = withObservationTracking {
            store.value
        } onChange: { [weak self, weak store] in
            guard let store else { return }
            Task { @MainActor [weak self] in
                self?.observe(store, update: update)
            }
        }
        update(next)
    }
}

@MainActor
func column(_ views: [NSView], gap: CGFloat = 8, inset: CGFloat = 0) -> SurfaceStack {
    let stack = SurfaceStack(gap: gap, inset: inset)
    stack.setContent(views)
    return stack
}

@MainActor
func row(_ views: [NSView], gap: CGFloat = 8, inset: CGFloat = 0, equal: Bool = false) -> SurfaceStack {
    let stack = SurfaceStack(.horizontal, gap: gap, inset: inset)
    if equal { stack.distribution = .fillEqually }
    stack.setContent(views)
    return stack
}

@MainActor
func card(_ views: [NSView], gap: CGFloat = 8, inset: CGFloat = 10) -> SurfaceStack {
    let stack = column(views, gap: gap, inset: inset)
    stack.decorate(CalmNativeTheme.Surface.card, border: .separatorColor)
    return stack
}

@MainActor
func spring() -> NSView {
    let view = NSView()
    view.widthAnchor.constraint(greaterThanOrEqualToConstant: 0).isActive = true
    view.heightAnchor.constraint(greaterThanOrEqualToConstant: 0).isActive = true
    return view
}

@MainActor
func divider() -> NSView {
    let box = NSBox()
    box.boxType = .separator
    return box
}

extension NSView {
    // The document is flipped, but its inner stack may use a bottom-left origin.
    func scrollPageToTop() {
        guard let scroll = enclosingScrollView else { return }
        scroll.contentView.scroll(to: .zero)
        scroll.reflectScrolledClipView(scroll.contentView)
    }

    @discardableResult
    func sized(width: CGFloat? = nil, height: CGFloat? = nil) -> Self {
        if let width { widthAnchor.constraint(equalToConstant: width).isActive = true }
        if let height { heightAnchor.constraint(equalToConstant: height).isActive = true }
        return self
    }

    func pin(_ child: NSView) {
        child.translatesAutoresizingMaskIntoConstraints = false
        addSubview(child)
        NSLayoutConstraint.activate([
            child.leadingAnchor.constraint(equalTo: leadingAnchor),
            child.trailingAnchor.constraint(equalTo: trailingAnchor),
            child.topAnchor.constraint(equalTo: topAnchor),
            child.bottomAnchor.constraint(equalTo: bottomAnchor)
        ])
    }
}

private final class FlippedDocument: NSView {
    override var isFlipped: Bool { true }
}

@MainActor
func scrolling(_ body: NSView, horizontal: Bool = false) -> NSScrollView {
    let scroll = NSScrollView()
    scroll.drawsBackground = false
    scroll.hasVerticalScroller = !horizontal
    scroll.autohidesScrollers = true
    scroll.scrollerStyle = .overlay
    scroll.automaticallyAdjustsContentInsets = false
    let document = FlippedDocument()
    document.translatesAutoresizingMaskIntoConstraints = false
    document.pin(body)
    scroll.documentView = document
    let clip = scroll.contentView
    NSLayoutConstraint.activate([
        document.leadingAnchor.constraint(equalTo: clip.leadingAnchor),
        document.topAnchor.constraint(equalTo: clip.topAnchor),
        horizontal ? document.heightAnchor.constraint(equalTo: clip.heightAnchor)
                   : document.widthAnchor.constraint(equalTo: clip.widthAnchor)
    ])
    return scroll
}

@MainActor
func columns(_ views: [NSView]) -> NSView {
    let stack = row(views, gap: 0)
    for view in views { view.heightAnchor.constraint(equalTo: stack.heightAnchor).isActive = true }
    return stack
}

final class ErrorRegion: SurfaceStack {
    init(bridge: SonoriBridge) {
        super.init(gap: 0)
        observe(bridge.lastErrorStore) { [weak self, weak bridge] error in
            guard let self, let bridge else { return }
            self.setContent([errorBanner(error, bridge: bridge) ?? NSView().sized(height: 0)])
        }
    }
}
