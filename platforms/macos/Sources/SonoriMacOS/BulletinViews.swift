import AppKit
import SwiftUI

public struct BulletinRootView: View {
    @ObservedObject public var bridge: SonoriBridge
    public let snapshot: BulletinOverlaySnapshot
    public let topCollarHeight: CGFloat
    public var onDragChanged: (CGSize) -> Void
    public var onDragEnded: (CGSize) -> Void
    @Environment(\.colorScheme) private var colorScheme

    public init(
        bridge: SonoriBridge,
        snapshot: BulletinOverlaySnapshot,
        topCollarHeight: CGFloat = 0,
        onDragChanged: @escaping (CGSize) -> Void = { _ in },
        onDragEnded: @escaping (CGSize) -> Void = { _ in }
    ) {
        self.bridge = bridge; self.snapshot = snapshot; self.topCollarHeight = topCollarHeight
        self.onDragChanged = onDragChanged; self.onDragEnded = onDragEnded
    }

    public var body: some View {
        VStack(spacing: 0) {
            if topCollarHeight > 0 { Color.black.frame(height: topCollarHeight) }
            if snapshot.surface == .notchBadge && !snapshot.notchExpanded { notchBadgeBody } else { stackBody }
        }
    }

    private var notchBadgeBody: some View {
        Button { bridge.send(.setNotchTrayExpanded(true)) } label: {
            HStack(spacing: 8) {
                Circle().fill(snapshot.unreadCount > 0 ? Color.teal : Color.secondary).frame(width: 7, height: 7)
                Text(snapshot.collapsedBadgeTitle).font(.system(size: 11, weight: .semibold).monospacedDigit())
                Text(snapshot.collapsedBadgeHeadline).font(.system(size: 13)).foregroundStyle(.secondary).lineLimit(1)
                    .frame(maxWidth: .infinity, alignment: .leading)
                Image(systemName: "chevron.down").font(.system(size: 10, weight: .semibold)).foregroundStyle(.secondary)
            }
            .padding(.horizontal, 12)
            .frame(width: BulletinPanel.collapsedBadgeWidth, height: BulletinPanel.collapsedBadgeHeight)
            .background(
                Capsule(style: .continuous).fill(CalmNativeTheme.Surface.canvas(colorScheme))
                    .overlay(Capsule(style: .continuous).strokeBorder(Color.primary.opacity(CalmNativeTheme.Opacity.border), lineWidth: 1))
            )
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("sonori.bulletin.notchBadge")
        .accessibilityLabel("展开静音简报")
        .accessibilityValue(snapshot.collapsedBadgeTitle)
    }

    private var stackBody: some View {
        VStack(alignment: .leading, spacing: 8) {
            headerBar
            ForEach(snapshot.visibleSlips) { slip in
                BulletinSlipCardView(
                    slip: slip,
                    onJump: { bridge.send(.activateBulletinSlip(slip.conversationKey)) },
                    onDismiss: { bridge.send(.dismissBulletinSlip(slip.conversationKey)) }
                )
            }
            if let overflowLabel = snapshot.overflowBadgeLabel {
                Button { bridge.send(.setBulletinOverflowExpanded(!snapshot.overflowExpanded)) } label: {
                    HStack {
                        Image(systemName: snapshot.overflowExpanded ? "chevron.up" : "tray.full").font(.system(size: 11))
                        Text(overflowLabel).font(.system(size: 11, weight: .semibold).monospacedDigit())
                        Spacer()
                    }
                    .padding(.horizontal, 10).frame(minHeight: 28)
                    .background(RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.base, style: .continuous).fill(CalmNativeTheme.Surface.card(colorScheme)))
                }
                .buttonStyle(.plain)
                .accessibilityIdentifier("sonori.bulletin.overflow")
            }
        }
        .padding(10).frame(width: BulletinPanel.stackWidth)
        .background(
            RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.xl, style: .continuous).fill(CalmNativeTheme.Surface.canvas(colorScheme))
                .overlay(RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.xl, style: .continuous).strokeBorder(Color.primary.opacity(CalmNativeTheme.Opacity.border), lineWidth: 1))
        )
    }

    private var headerBar: some View {
        HStack(spacing: 8) {
            Image(systemName: "line.3.horizontal").font(.system(size: 11, weight: .semibold)).foregroundStyle(.secondary)
            Text(snapshot.unreadCount > 0 ? "静音简报 · \(snapshot.unreadCount) 待阅" : "静音简报").font(.system(size: 13, weight: .semibold))
            Spacer()
            if snapshot.visitedCount > 0 {
                Button("清理已阅") { bridge.send(.clearVisitedBulletins) }
                    .buttonStyle(.plain).font(.system(size: 11)).foregroundStyle(.secondary).frame(minHeight: 28)
                    .accessibilityIdentifier("sonori.bulletin.clearVisited")
            }
            Button("清空") { bridge.send(.clearAllBulletins) }
                .buttonStyle(.plain).font(.system(size: 11)).foregroundStyle(.secondary).frame(minHeight: 28)
                .accessibilityIdentifier("sonori.bulletin.clearAll")
            Button {
                bridge.send(.setBulletinSurface(snapshot.surface == .notchBadge ? .cornerStack : .notchBadge))
            } label: {
                Image(systemName: snapshot.surface == .notchBadge ? "pip.exit" : "menubar.dock.rectangle")
                    .font(.system(size: 12)).frame(width: 28, height: 28)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(snapshot.surface == .notchBadge ? "移至屏幕角落便签栈" : "停靠至灵动岛微章")
            if snapshot.surface == .notchBadge {
                Button { bridge.send(.setNotchTrayExpanded(false)) } label: {
                    Image(systemName: "chevron.up").font(.system(size: 11, weight: .semibold)).frame(width: 28, height: 28)
                }
                .buttonStyle(.plain).accessibilityLabel("收起灵动岛面板")
            }
        }
        .contentShape(Rectangle())
        .gesture(DragGesture(minimumDistance: 4, coordinateSpace: .global).onChanged { onDragChanged($0.translation) }.onEnded { onDragEnded($0.translation) })
    }
}

public struct BulletinSlipCardView: View {
    public let slip: BulletinSlipSnapshot
    public let onJump: () -> Void
    public let onDismiss: () -> Void
    @Environment(\.colorScheme) private var colorScheme

    public init(slip: BulletinSlipSnapshot, onJump: @escaping () -> Void, onDismiss: @escaping () -> Void) {
        self.slip = slip; self.onJump = onJump; self.onDismiss = onDismiss
    }

    public var body: some View {
        let isVisited = slip.readState == .visited
        let accent = CalmNativeTheme.color(hex: slip.brandTile.hexColor)
        HStack(alignment: .top, spacing: 8) {
            RoundedRectangle(cornerRadius: 2, style: .continuous).fill(accent.opacity(isVisited ? 0.35 : 0.95)).frame(width: 3)
            Button(action: onJump) {
                VStack(alignment: .leading, spacing: 4) {
                    HStack(spacing: 6) {
                        BrandTileView(spec: slip.brandTile, size: 16)
                        Text(slip.projectTitle).font(.system(size: 13, weight: .semibold)).lineLimit(1)
                        if let tag = slip.sessionDisambiguator {
                            Text(tag).font(.system(size: 11, design: .monospaced)).foregroundStyle(.secondary)
                        }
                        Spacer()
                        HStack(spacing: 3) {
                            Image(systemName: isVisited ? "arrow.uturn.forward.circle" : "circle.fill").font(.system(size: isVisited ? 10 : 6))
                            Text(slip.statusBadgeLabel).font(.system(size: 11))
                        }
                        .foregroundStyle(isVisited ? Color.secondary : Color.teal)
                    }
                    Text(slip.headline).font(.system(size: 13, weight: .semibold)).lineLimit(1).frame(maxWidth: .infinity, alignment: .leading)
                    Text(slip.lead).font(.system(size: 13)).foregroundStyle(.primary.opacity(isVisited ? 0.68 : 0.90)).lineLimit(3)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    ForEach(slip.highlights, id: \.self) { item in
                        Text(item).font(.system(size: 13)).foregroundStyle(.secondary).lineLimit(1)
                    }
                    Text(slip.jumpFailureText ?? slip.jumpLabel).font(.system(size: 11))
                        .foregroundStyle(slip.jumpFailureText == nil ? Color.secondary : CalmNativeTheme.Surface.caution(colorScheme))
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain).accessibilityIdentifier(slip.axSlipId)
            .accessibilityLabel("\(slip.jumpLabel)，\(slip.headline)").accessibilityValue(slip.statusBadgeLabel)

            Button(action: onDismiss) {
                Image(systemName: "checkmark").font(.system(size: 11, weight: .semibold)).foregroundStyle(.secondary)
                    .frame(width: 28, height: 28).contentShape(Rectangle())
            }
            .buttonStyle(.plain).accessibilityIdentifier(slip.axDismissId).accessibilityLabel("归档 \(slip.projectTitle) 便签")
        }
        .padding(8).opacity(isVisited ? CalmNativeTheme.Opacity.mutedRow + 0.18 : 1.0)
        .background(
            RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg, style: .continuous).fill(CalmNativeTheme.Surface.card(colorScheme))
                .overlay(RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg, style: .continuous).strokeBorder(Color.primary.opacity(CalmNativeTheme.Opacity.border), lineWidth: 1))
        )
        .accessibilityElement(children: .contain)
    }
}
