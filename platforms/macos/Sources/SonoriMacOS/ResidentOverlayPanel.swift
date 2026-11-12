import AppKit

// NSPanel enables hidesOnDeactivate by default, causing WindowServer to hide
// accessory-app overlays whenever NSApplication.shared.isActive is false.
@MainActor
open class ResidentOverlayPanel: NSPanel {
    override public final var hidesOnDeactivate: Bool {
        get { false }
        set {}
    }

    public init(
        contentRect: NSRect,
        styleMask: NSWindow.StyleMask = [.borderless, .nonactivatingPanel]
    ) {
        super.init(
            contentRect: contentRect,
            styleMask: styleMask.union([.nonactivatingPanel]),
            backing: .buffered,
            defer: false
        )
        super.hidesOnDeactivate = false
        self.animationBehavior = .none
        self.isFloatingPanel = true
        self.isOpaque = false
        self.backgroundColor = .clear
        self.hasShadow = true
        self.isMovableByWindowBackground = false
    }

    public func presentOverlay(makeKeyPanel: Bool) {
        orderFrontRegardless()
        if makeKeyPanel && canBecomeKey {
            makeKey()
        }
    }
}
