import SwiftUI

struct LineupSidebarView: View {
    let bridge: SonoriBridge
    let vm: LineupWallViewModel
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: CalmNativeTheme.Space.sm) {
                if vm.showsSetupProgressBanner {
                    LineupSetupProgressCard(bridge: bridge, vm: vm)
                }
                LineupAllPlatformsRow(bridge: bridge, vm: vm)
                Text("智能体平台")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundStyle(.secondary)
                    .padding(.horizontal, CalmNativeTheme.Space.sm)
                    .padding(.top, CalmNativeTheme.Space.xs)
                ForEach(vm.platforms) { row in
                    LineupPlatformRowView(
                        row: row,
                        onSelect: { bridge.send(.selectLineupPlatform(row.id)) },
                        onInspect: { bridge.send(.openSettingsTo(tab: .platforms, platformId: row.id)) }
                    )
                    .equatable()
                }
            }
            .padding(CalmNativeTheme.Space.md)
        }
        .background(CalmNativeTheme.Surface.card(colorScheme).opacity(0.55))
    }
}

private struct LineupSetupProgressCard: View {
    let bridge: SonoriBridge
    let vm: LineupWallViewModel
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text("平台接入进度")
                    .font(.system(size: 12, weight: .semibold))
                Spacer()
                Text("\(vm.connectedPlatformCount)/\(vm.totalPlatformCount)")
                    .font(.system(size: 11).monospacedDigit())
                    .foregroundStyle(.secondary)
            }
            HStack(spacing: 8) {
                Button("接入引导") { bridge.send(.openWindow(.onboarding)) }
                    .controlSize(.small)
                Button("平台设置") {
                    bridge.send(.openSettingsTo(tab: .platforms, platformId: nil))
                }
                .controlSize(.small)
            }
        }
        .padding(10)
        .background(
            RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg)
                .fill(CalmNativeTheme.Surface.card(colorScheme))
                .overlay(
                    RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg)
                        .strokeBorder(Color.primary.opacity(CalmNativeTheme.Opacity.border), lineWidth: 1)
                )
        )
    }
}

private struct LineupAllPlatformsRow: View {
    let bridge: SonoriBridge
    let vm: LineupWallViewModel

    var body: some View {
        let selected = vm.selectedPlatformId == nil
        Button {
            bridge.send(.selectLineupPlatform(nil))
        } label: {
            HStack(spacing: 10) {
                Image(systemName: "square.grid.2x2.fill")
                    .font(.system(size: 14))
                    .frame(width: 28, height: 28)
                    .background(
                        RoundedRectangle(cornerRadius: 7, style: .continuous)
                            .fill(Color.primary.opacity(0.10))
                    )
                Text("全部")
                    .font(.system(size: 13, weight: selected ? .semibold : .regular))
                Spacer()
                Text("\(vm.allSpeakersCount)")
                    .font(.system(size: 11).monospacedDigit())
                    .foregroundStyle(.secondary)
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 6)
            .background(
                RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.base)
                    .fill(Color.primary.opacity(selected ? CalmNativeTheme.Opacity.selected : 0))
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("sonori.lineup.platform.all")
    }
}

private struct LineupPlatformRowView: View, Equatable {
    let row: LineupPlatformRowSnapshot
    let onSelect: () -> Void
    let onInspect: () -> Void

    nonisolated static func == (lhs: Self, rhs: Self) -> Bool { lhs.row == rhs.row }

    var body: some View {
        HStack(spacing: 10) {
            Button(action: onSelect) {
                HStack(spacing: 10) {
                    BrandTileView(spec: row.brandTile, size: 28)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(row.name)
                            .font(.system(size: 13, weight: row.isSelected ? .semibold : .medium))
                            .lineLimit(1)
                        HStack(spacing: 4) {
                            Circle()
                                .fill(row.enabled ? Color.green : Color.secondary.opacity(0.4))
                                .frame(width: 6, height: 6)
                            Text(row.linkLabel)
                                .font(.system(size: 11))
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                        }
                    }
                    Spacer()
                    Text("\(row.speakerCount)")
                        .font(.system(size: 11).monospacedDigit())
                        .foregroundStyle(.secondary)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityIdentifier("sonori.lineup.platform.\(row.id)")

            Button(action: onInspect) {
                Image(systemName: "info.circle")
                    .font(.system(size: 12))
                    .foregroundStyle(.secondary)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("配置 \(row.name)")
            .accessibilityIdentifier("sonori.lineup.platform.info.\(row.id)")
        }
        .padding(.horizontal, 8)
        .frame(height: CalmNativeTheme.Size.lineupSidebarRowHeight)
        .background(
            RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.base)
                .fill(Color.primary.opacity(row.isSelected ? CalmNativeTheme.Opacity.selected : 0))
        )
    }
}
