import SwiftUI

struct MenuBarStatusHeaderView: View {
    let vm: MenuBarPanelViewModel
    let bellState: SuzuBellState

    var body: some View {
        HStack(spacing: 6) {
            Circle()
                .fill(phaseDotColor)
                .frame(width: 7, height: 7)
            Text(vm.statusHeadline)
                .font(.system(size: 12, weight: .semibold))
                .accessibilityIdentifier(vm.phaseIdentifier)
            Spacer()
            Text(vm.pendingBadgeText)
                .font(.system(size: 11).monospacedDigit())
                .foregroundStyle(.secondary)
                .accessibilityIdentifier(vm.pendingIdentifier)
        }
    }

    private var phaseDotColor: Color {
        switch bellState {
        case .quiet: return .secondary
        case .speaking: return .green
        case .pending: return .orange
        case .paused: return .yellow
        case .doNotDisturb: return .purple
        case .silentBulletin: return .teal
        }
    }
}

struct MenuBarUpdatePillRow: View {
    let pill: MenuBarUpdatePillSnapshot
    let onTap: () -> Void

    var body: some View {
        Button(action: onTap) {
            HStack(spacing: 6) {
                Image(systemName: "arrow.down.circle.fill")
                    .font(.system(size: 11))
                    .foregroundStyle(pill.isReadyToInstall ? .green : .accentColor)
                    .accessibilityHidden(true)
                Text(pill.title)
                    .font(.system(size: 11, weight: .medium))
                    .foregroundStyle(.primary)
                Spacer()
                Text(pill.actionLabel)
                    .font(.system(size: 10, weight: .semibold))
                    .foregroundStyle(pill.isReadyToInstall ? .green : .secondary)
                Image(systemName: "chevron.right")
                    .font(.system(size: 9))
                    .foregroundStyle(.secondary)
                    .accessibilityHidden(true)
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 5)
            .background(
                RoundedRectangle(cornerRadius: 6, style: .continuous)
                    .fill(Color.primary.opacity(0.06))
            )
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier(pill.axId)
        .accessibilityLabel(pill.title)
        .accessibilityValue(pill.actionLabel)
    }
}

struct MenuBarBroadcastModeBar: View {
    let bridge: SonoriBridge
    let activeMode: BroadcastMode

    var body: some View {
        HStack(spacing: 6) {
            ForEach(BroadcastMode.allCases, id: \.self) { mode in
                let selected = activeMode == mode
                Button(mode.title) { bridge.send(.setBroadcastMode(mode)) }
                    .buttonStyle(.plain)
                    .focusEffectDisabled()
                    .font(.system(size: 11, weight: selected ? .semibold : .regular))
                    .padding(.horizontal, 8)
                    .padding(.vertical, 4)
                    .frame(maxWidth: .infinity)
                    .background(
                        RoundedRectangle(cornerRadius: 6, style: .continuous)
                            .fill(Color.primary.opacity(selected ? 0.15 : 0.05))
                    )
                    .accessibilityIdentifier("sonori.menu.mode.\(mode.rawValue)")
            }
        }
    }
}

struct MenuBarNowPlayingCard: View {
    let bridge: SonoriBridge
    let vm: MenuBarPanelViewModel
    let nowPlaying: NowPlayingSnapshot
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(nowPlaying.speakerTitle).font(.system(size: 12, weight: .semibold)).lineLimit(1)
                Spacer()
                Text(nowPlaying.voiceSummary).font(.system(size: 11)).foregroundStyle(.secondary).lineLimit(1)
            }
            Text(nowPlaying.bodyText)
                .font(.system(size: 12))
                .foregroundStyle(.primary.opacity(0.88))
                .lineLimit(3)
                .frame(maxWidth: .infinity, alignment: .leading)
            HStack(spacing: 6) {
                Button(vm.pauseButtonTitle) { bridge.send(.togglePause) }
                    .disabled(!nowPlaying.canPauseOrResume).frame(maxWidth: .infinity).accessibilityIdentifier(vm.pauseIdentifier)
                Button("跳过") { bridge.send(.skipPlayback) }
                    .disabled(!nowPlaying.canSkip).frame(maxWidth: .infinity).accessibilityIdentifier(vm.skipIdentifier)
                Button(vm.isQuietActive ? "关闭勿扰" : "勿扰") { bridge.send(.toggleQuiet(!vm.isQuietActive)) }
                    .frame(maxWidth: .infinity).accessibilityIdentifier(vm.quietIdentifier)
            }
            .controlSize(.small)
        }
        .padding(10)
        .background(
            RoundedRectangle(cornerRadius: 8)
                .fill(CalmNativeTheme.Surface.card(colorScheme))
                .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(Color.primary.opacity(0.12), lineWidth: 1))
        )
    }
}

struct MenuBarGlobalPersonaSection: View {
    let bridge: SonoriBridge
    let chips: [PersonaChipSnapshot]
    let onManagePersonas: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text("播报风格")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundStyle(.secondary)
                Spacer()
                Button("管理…", action: onManagePersonas)
                    .buttonStyle(.plain)
                    .focusEffectDisabled()
                    .font(.system(size: 11))
                    .foregroundStyle(.secondary)
                    .accessibilityIdentifier("sonori.persona.settings")
            }
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    ForEach(chips) { chip in
                        Button(chip.title) {
                            let target: String? = chip.id == "standard" ? nil : chip.id
                            bridge.send(.setGlobalPersona(target))
                        }
                        .buttonStyle(.plain)
                        .focusEffectDisabled()
                        .font(.system(size: 11, weight: chip.isSelected ? .semibold : .regular))
                        .padding(.horizontal, 8)
                        .padding(.vertical, 4)
                        .background(Capsule().fill(Color.primary.opacity(chip.isSelected ? 0.15 : 0.06)))
                        .overlay(Capsule().strokeBorder(Color.primary.opacity(chip.isSelected ? 0.35 : 0.0), lineWidth: 1))
                        .accessibilityValue(chip.isSelected ? "已选中" : "未选中")
                        .accessibilityAddTraits(chip.isSelected ? .isSelected : [])
                        .accessibilityIdentifier(chip.axId)
                    }
                }
            }
        }
    }
}

struct MenuBarRecentDeliveriesSection: View {
    let bridge: SonoriBridge
    let vm: MenuBarPanelViewModel
    let onCopyExcerpt: (String) -> Void
    let onOpenLineupSpeaker: (String, SpeakerIdentity) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text("最近播报")
                .font(.system(size: 11, weight: .semibold))
                .foregroundStyle(.secondary)
            if vm.showsEmptyState {
                Text("尚未收到智能体回报")
                    .font(.system(size: 11))
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.vertical, 6)
            } else {
                ForEach(vm.visibleDeliveries) { item in
                    Button {
                        bridge.send(.retryReport(item.reportId))
                    } label: {
                        HStack(alignment: .top, spacing: 8) {
                            Circle()
                                .fill(Color.primary.opacity(0.25))
                                .frame(width: 6, height: 6)
                                .padding(.top, 5)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(item.speakerLabel)
                                    .font(.system(size: 11, weight: .medium))
                                    .lineLimit(1)
                                Text(item.bodyExcerpt)
                                    .font(.system(size: 11))
                                    .foregroundStyle(.secondary)
                                    .lineLimit(1)
                            }
                            Spacer()
                        }
                        .padding(.vertical, 3)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .focusEffectDisabled()
                    .contextMenu {
                        Button("复制原文") { onCopyExcerpt(item.bodyExcerpt) }
                        Button("在阵容里调整…") {
                            onOpenLineupSpeaker(item.platformId, item.speaker)
                        }
                        Button("平台默认…") {
                            onOpenLineupSpeaker(item.platformId, .platformSpeaker(item.platformId))
                        }
                    }
                }
            }
        }
    }
}

struct MenuBarBottomActionsSection: View {
    let bridge: SonoriBridge
    let vm: MenuBarPanelViewModel
    let onOpenShellWindow: (ShellWindowId) -> Void
    let onQuit: () -> Void

    var body: some View {
        VStack(spacing: 6) {
            HStack(spacing: 6) {
                Button("阵容 ⌘L") { onOpenShellWindow(.lineup) }
                    .frame(maxWidth: .infinity)
                    .accessibilityIdentifier(vm.lineupButtonIdentifier)
                Button("设置 ⌘,") { onOpenShellWindow(.settings) }
                    .frame(maxWidth: .infinity)
                    .accessibilityIdentifier(vm.settingsButtonIdentifier)
            }
            .controlSize(.small)
            HStack {
                Button(vm.isQuietActive ? "✓ 勿扰 ⇧⌘D" : "勿扰 ⇧⌘D") {
                    bridge.send(.toggleQuiet(!vm.isQuietActive))
                }
                .buttonStyle(.plain)
                .focusEffectDisabled()
                .font(.system(size: 11))
                Spacer()
                Button("退出 ⌘Q") { onQuit() }
                    .buttonStyle(.plain)
                    .focusEffectDisabled()
                    .font(.system(size: 11))
                    .accessibilityIdentifier(vm.quitButtonIdentifier)
            }
        }
    }
}
