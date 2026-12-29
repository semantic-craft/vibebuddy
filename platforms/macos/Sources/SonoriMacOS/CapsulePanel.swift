import AppKit

private final class DismissTaskBox: @unchecked Sendable {
    private let lock = NSLock()
    private var task: Task<Void, Never>?

    func replace(with next: Task<Void, Never>?) {
        lock.lock()
        let prev = task
        task = next
        lock.unlock()
        prev?.cancel()
    }

    func cancel() {
        replace(with: nil)
    }

    deinit {
        cancel()
    }
}

@MainActor
public final class CapsulePanel: ResidentOverlayPanel {
    public static let defaultSize = NSSize(width: 520, height: 48)
    public static let topOffset: CGFloat = 80
    public static let horizontalMargin: CGFloat = 32
    public static let autoDismissNanoseconds: UInt64 = 4_000_000_000
    public static let closeButtonIdentifier = "sonori.capsule.close"

    public private(set) var currentState: CapsulePanelState = CapsulePanelState()
    public var onDismissRequested: (@MainActor () -> Void)?
    private let dismissTaskBox = DismissTaskBox()

    public init(onDismissRequested: (@MainActor () -> Void)? = nil) {
        self.onDismissRequested = onDismissRequested
        super.init(contentRect: NSRect(origin: .zero, size: Self.defaultSize))
        self.level = .floating
        self.collectionBehavior = [.canJoinAllSpaces, .fullScreenNone]
        self.setAccessibilityIdentifier("sonori.capsule.panel")
    }

    override public var canBecomeKey: Bool { false }
    override public var canBecomeMain: Bool { false }

    public static func targetFrame(in visibleFrame: NSRect) -> NSRect {
        let clampedWidth = min(
            Self.defaultSize.width,
            max(120, visibleFrame.width - Self.horizontalMargin)
        )
        let x = visibleFrame.midX - clampedWidth * 0.5
        let y = visibleFrame.maxY - Self.topOffset
        return NSRect(x: x, y: y, width: clampedWidth, height: Self.defaultSize.height)
    }

    public func apply(
        state: CapsulePanelState,
        visibleFrame: NSRect? = NSScreen.main?.visibleFrame,
        showOnScreen: Bool = true
    ) {
        let previousGeneration = currentState.dismissalGeneration
        let wasVisible = currentState.isVisible
        currentState = state
        guard state.isVisible else {
            dismissTaskBox.cancel()
            orderOut(nil)
            return
        }

        refreshContentView()

        if let frame = visibleFrame {
            setFrame(Self.targetFrame(in: frame), display: false)
        }

        if showOnScreen {
            presentOverlay(makeKeyPanel: false)
        }
        if !wasVisible || state.dismissalGeneration != previousGeneration {
            scheduleAutoDismiss(for: state.dismissalGeneration)
        }
    }

    public func dismissImmediately() {
        dismissTaskBox.cancel()
        currentState = CapsulePanelState(
            isVisible: false,
            speakerTitle: currentState.speakerTitle,
            text: currentState.text,
            sourcePlatform: currentState.sourcePlatform,
            dismissalGeneration: currentState.dismissalGeneration,
            shownAtSecs: nil
        )
        orderOut(nil)
        onDismissRequested?()
    }

    private func scheduleAutoDismiss(for generation: UInt64) {
        let delay = Self.autoDismissNanoseconds
        let next = Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: delay)
            guard !Task.isCancelled, let self else { return }
            guard self.currentState.isVisible, self.currentState.dismissalGeneration == generation else {
                return
            }
            self.dismissImmediately()
        }
        dismissTaskBox.replace(with: next)
    }

    private func refreshContentView() {
        let close = iconButton("xmark", "关闭通知胶囊", Self.closeButtonIdentifier) { [weak self] in
            self?.dismissImmediately()
        }
        let speaker = heading(currentState.speakerTitle.isEmpty ? "VibeBuddy" : currentState.speakerTitle, 13)
        speaker.setContentCompressionResistancePriority(.defaultHigh, for: .horizontal)
        let text = detail(currentState.text, lines: 1)
        let dot = symbol("circle.fill", color: .systemGreen, size: 7)
        let content = row([dot, speaker, text, close], gap: 10)
        content.edgeInsets = NSEdgeInsets(top: 0, left: 14, bottom: 0, right: 14)
        content.decorate(CalmNativeTheme.Surface.card.withAlphaComponent(0.96), radius: 24, border: .separatorColor)
        contentView = content
    }
}
