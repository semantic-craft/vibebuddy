import AppKit
import SwiftUI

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
    private var hostingView: FirstMouseHostingView<CapsuleContentView>?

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
        let view = CapsuleContentView(
            state: currentState,
            onClose: { [weak self] in self?.dismissImmediately() }
        )
        if let hostingView {
            hostingView.rootView = view
        } else {
            let hosting = FirstMouseHostingView(rootView: view)
            self.hostingView = hosting
            contentView = hosting
        }
    }
}

public struct CapsuleContentView: View {
    public let state: CapsulePanelState
    public let onClose: () -> Void
    @Environment(\.colorScheme) private var colorScheme

    public init(state: CapsulePanelState, onClose: @escaping () -> Void) {
        self.state = state
        self.onClose = onClose
    }

    private var surfaceColor: Color {
        CalmNativeTheme.Surface.card(colorScheme).opacity(0.96)
    }

    public var body: some View {
        HStack(spacing: 10) {
            Circle()
                .fill(Color.green)
                .frame(width: 7, height: 7)
            Text(state.speakerTitle.isEmpty ? "VibeBuddy" : state.speakerTitle)
                .font(.system(size: 12, weight: .semibold))
                .lineLimit(1)
            Text(state.text)
                .font(.system(size: 12))
                .foregroundStyle(.secondary)
                .lineLimit(1)
                .frame(maxWidth: .infinity, alignment: .leading)
            Button(action: onClose) {
                Image(systemName: "xmark")
                    .font(.system(size: 10, weight: .semibold))
                    .foregroundStyle(.secondary)
                    .frame(width: 20, height: 20)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("关闭通知胶囊")
            .accessibilityIdentifier(CapsulePanel.closeButtonIdentifier)
        }
        .padding(.horizontal, 14)
        .frame(maxWidth: .infinity)
        .frame(height: CapsulePanel.defaultSize.height)
        .background(
            Capsule()
                .fill(surfaceColor)
                .overlay(
                    Capsule()
                        .strokeBorder(Color.primary.opacity(0.12), lineWidth: 1)
                )
        )
    }
}
