import AppKit
import SwiftUI

@MainActor
public final class CapsulePanel: NSPanel {
    public static let defaultSize = NSSize(width: 520, height: 48)
    public static let topOffset: CGFloat = 80
    public static let horizontalMargin: CGFloat = 32
    public static let autoDismissNanoseconds: UInt64 = 4_000_000_000
    public static let closeButtonIdentifier = "sonori.capsule.close"

    public private(set) var currentState: CapsulePanelState = CapsulePanelState()
    public var onDismissRequested: (@MainActor () -> Void)?
    private var dismissTask: Task<Void, Never>?
    private var hostingView: FirstMouseHostingView<CapsuleContentView>?

    public init(onDismissRequested: (@MainActor () -> Void)? = nil) {
        self.onDismissRequested = onDismissRequested
        let initialRect = NSRect(origin: .zero, size: Self.defaultSize)
        super.init(
            contentRect: initialRect,
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: false
        )
        self.isFloatingPanel = true
        self.level = .floating
        self.collectionBehavior = [.canJoinAllSpaces, .fullScreenNone]
        self.isOpaque = false
        self.backgroundColor = .clear
        self.hasShadow = true
        self.hidesOnDeactivate = false
        self.isMovableByWindowBackground = false
        self.setAccessibilityIdentifier("sonori.capsule.panel")
        refreshContentView()
    }

    deinit {
        dismissTask?.cancel()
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
        refreshContentView()

        if let frame = visibleFrame {
            setFrame(Self.targetFrame(in: frame), display: false)
        }

        if state.isVisible {
            if showOnScreen {
                orderFrontRegardless()
            }
            if !wasVisible || state.dismissalGeneration != previousGeneration {
                scheduleAutoDismiss(for: state.dismissalGeneration)
            }
        } else {
            dismissTask?.cancel()
            dismissTask = nil
            orderOut(nil)
        }
    }

    public func dismissImmediately() {
        dismissTask?.cancel()
        dismissTask = nil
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
        dismissTask?.cancel()
        let delay = Self.autoDismissNanoseconds
        dismissTask = Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: delay)
            guard !Task.isCancelled, let self else { return }
            guard self.currentState.isVisible, self.currentState.dismissalGeneration == generation else {
                return
            }
            self.dismissImmediately()
        }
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
        colorScheme == .dark
            ? Color(.sRGB, red: 0.150, green: 0.141, blue: 0.130, opacity: 0.96)
            : Color(.sRGB, red: 0.953, green: 0.941, blue: 0.918, opacity: 0.96)
    }

    public var body: some View {
        HStack(spacing: 10) {
            Circle()
                .fill(Color.green)
                .frame(width: 7, height: 7)
            Text(state.speakerTitle.isEmpty ? "Sonori" : state.speakerTitle)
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
            .accessibilityIdentifier(CapsulePanel.closeButtonIdentifier)
        }
        .padding(.horizontal, 14)
        .frame(width: CapsulePanel.defaultSize.width, height: CapsulePanel.defaultSize.height)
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
