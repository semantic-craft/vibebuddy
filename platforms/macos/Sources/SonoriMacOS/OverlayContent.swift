import AppKit

/// The panel owns its frame. Measure only the scroll document, never the
/// window's content view, so a tall stack can be clipped to the visible screen.
final class OverlayContent: NSView {
    private let document = SurfaceStack(gap: 0)
    private let scroll: NSScrollView
    private lazy var panelWidth = widthAnchor.constraint(equalToConstant: 0)

    init(width: CGFloat) {
        scroll = scrolling(document)
        super.init(frame: NSRect(x: 0, y: 0, width: width, height: 30))
        scroll.frame = bounds
        scroll.autoresizingMask = [.width, .height]
        addSubview(scroll)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    override var mouseDownCanMoveWindow: Bool { false }

    func display(_ view: NSView, width: CGFloat) {
        panelWidth.constant = width
        panelWidth.isActive = true
        document.setContent([view])
    }

    func measuredFittingSize() -> NSSize {
        scroll.layoutSubtreeIfNeeded()
        return document.fittingSize
    }
}
