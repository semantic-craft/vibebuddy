import SwiftUI

struct BroadcastFeedView: View {
    @Bindable var store: BroadcastStore

    var body: some View {
        ScrollView {
            LazyVStack(spacing: 14) {
                statusHeaderCard
                filterBar
                if store.filteredItems.isEmpty {
                    emptyStateCard
                } else {
                    ForEach(store.filteredItems) { item in
                        BroadcastCardRow(
                            item: item,
                            isCurrent: store.player.currentItem?.id == item.id,
                            isPlaying: store.player.currentItem?.id == item.id && store.player.isPlaying,
                            onSelect: {
                                store.presentedDetailItem = item
                            },
                            onPlayToggle: {
                                if store.player.currentItem?.id == item.id {
                                    store.player.togglePlayPause(fallbackItem: item)
                                } else {
                                    store.play(item)
                                }
                            }
                        )
                    }
                }
            }
            .padding(.horizontal, 16)
            .padding(.top, 8)
            .padding(.bottom, 24)
        }
        .background(Color(.systemGroupedBackground))
        .navigationTitle("VibeBuddy")
        .navigationBarTitleDisplayMode(.large)
        .refreshable {
            if !store.isDemoMode {
                await store.refresh()
            }
        }
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                HStack(spacing: 12) {
                    if !store.isDemoMode {
                        Button {
                            Task { await store.refresh() }
                        } label: {
                            if store.isSyncing {
                                ProgressView()
                                    .controlSize(.small)
                            } else {
                                Image(systemName: "arrow.clockwise")
                            }
                        }
                        .disabled(store.isSyncing)
                        .accessibilityLabel("Sync broadcasts from iCloud")
                        .accessibilityIdentifier("feed_sync_button")
                    }

                    Button {
                        store.isShowingSettings = true
                    } label: {
                        Image(systemName: "gearshape")
                    }
                    .accessibilityLabel("Open Settings")
                    .accessibilityIdentifier("feed_settings_button")
                }
            }
        }
        .safeAreaInset(edge: .bottom) {
            MiniRadioPlayerBar(store: store) { current in
                store.presentedDetailItem = current
            }
        }
    }

    private var statusHeaderCard: some View {
        HStack(spacing: 12) {
            Image(systemName: store.isDemoMode ? "waveform.circle.fill" : statusSymbol)
                .font(.system(size: 22, weight: .semibold))
                .foregroundStyle(store.isDemoMode ? Color.accentColor : statusColor)

            VStack(alignment: .leading, spacing: 2) {
                Text(store.isDemoMode ? "Demo Mode Active" : store.syncAvailability.shortLabel)
                    .font(.subheadline.weight(.semibold))
                Text(
                    store.isDemoMode
                        ? "3 real offline M4A briefings ready for lock-screen playback."
                        : store.syncAvailability.detailMessage
                )
                .font(.caption)
                .foregroundStyle(.secondary)
                .lineLimit(2)
            }

            Spacer(minLength: 4)

            if store.isDemoMode {
                Button("Live") {
                    store.exitDemoMode()
                }
                .font(.caption.weight(.semibold))
                .buttonStyle(.bordered)
                .controlSize(.small)
                .accessibilityLabel("Switch to live iCloud mode")
                .accessibilityIdentifier("feed_exit_demo_button")
            } else {
                Button("Demo") {
                    store.enterDemoMode()
                }
                .font(.caption.weight(.semibold))
                .buttonStyle(.borderedProminent)
                .controlSize(.small)
                .accessibilityLabel("Try Demo Mode with bundled audio")
                .accessibilityIdentifier("feed_enter_demo_button")
            }
        }
        .padding(14)
        .background(Color(.secondarySystemGroupedBackground), in: RoundedRectangle(cornerRadius: 16, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 16, style: .continuous)
                .strokeBorder(
                    (store.isDemoMode ? Color.accentColor : statusColor).opacity(0.22),
                    lineWidth: 1
                )
        )
    }

    private var filterBar: some View {
        HStack(spacing: 8) {
            ForEach(BroadcastFilter.allCases) { filter in
                let isSelected = store.selectedFilter == filter
                let count = badgeCount(for: filter)
                Button {
                    store.selectedFilter = filter
                } label: {
                    HStack(spacing: 5) {
                        Text(filter.title)
                        if count > 0 {
                            Text("\(count)")
                                .font(.caption2.weight(.bold).monospacedDigit())
                                .padding(.horizontal, 5)
                                .padding(.vertical, 1)
                                .background(
                                    isSelected ? Color.white.opacity(0.24) : Color.secondary.opacity(0.16),
                                    in: Capsule()
                                )
                        }
                    }
                    .font(.subheadline.weight(.medium))
                    .padding(.horizontal, 12)
                    .padding(.vertical, 7)
                    .frame(maxWidth: .infinity)
                    .background(
                        isSelected ? Color.accentColor : Color(.secondarySystemGroupedBackground),
                        in: Capsule()
                    )
                    .foregroundStyle(isSelected ? .white : .primary)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("\(filter.title) broadcasts, \(count) items")
                .accessibilityIdentifier("feed_filter_\(filter.rawValue)")
            }
        }
    }

    private var emptyStateCard: some View {
        VStack(spacing: 14) {
            Image(systemName: store.selectedFilter == .all ? "antenna.radiowaves.left.and.right" : "checkmark.circle")
                .font(.system(size: 36))
                .foregroundStyle(.secondary)

            Text(emptyTitle)
                .font(.headline)

            Text(emptySubtitle)
                .font(.subheadline)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
                .padding(.horizontal, 12)

            if !store.isDemoMode && store.selectedFilter == .all {
                Button {
                    store.enterDemoMode(autoPlay: false)
                } label: {
                    Label("Preview Demo Briefings", systemImage: "play.circle.fill")
                        .font(.subheadline.weight(.semibold))
                }
                .buttonStyle(.borderedProminent)
                .accessibilityLabel("Preview Demo Briefings with bundled M4A audio")
                .accessibilityIdentifier("empty_enter_demo_button")
            } else if store.selectedFilter != .all {
                Button("Show All Briefings") {
                    store.selectedFilter = .all
                }
                .buttonStyle(.bordered)
                .accessibilityLabel("Show all briefings")
                .accessibilityIdentifier("empty_reset_filter_button")
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 36)
        .padding(.horizontal, 20)
        .background(Color(.secondarySystemGroupedBackground), in: RoundedRectangle(cornerRadius: 18, style: .continuous))
    }

    private func badgeCount(for filter: BroadcastFilter) -> Int {
        switch filter {
        case .all: return store.activeItems.count
        case .unplayed: return store.unplayedCount
        case .attention: return store.attentionCount
        }
    }

    private var statusSymbol: String {
        switch store.syncAvailability {
        case .available: return "icloud.fill"
        case .simulatorUnavailable, .missingEntitlement: return "iphone.gen3.radiowaves.left.and.right"
        case .noAccount, .restricted: return "icloud.slash.fill"
        case .temporarilyUnavailable, .error: return "exclamationmark.icloud.fill"
        }
    }

    private var statusColor: Color {
        switch store.syncAvailability {
        case .available: return .green
        case .simulatorUnavailable, .missingEntitlement: return .orange
        case .noAccount, .restricted, .temporarilyUnavailable, .error: return .orange
        }
    }

    private var emptyTitle: String {
        switch store.selectedFilter {
        case .all: return "No Broadcasts Yet"
        case .unplayed: return "All Caught Up"
        case .attention: return "No Attention Alerts"
        }
    }

    private var emptySubtitle: String {
        switch store.selectedFilter {
        case .all:
            return "Voice briefings from VibeBuddy Mac appear here automatically through your private iCloud database. Try Demo Mode anytime to listen offline."
        case .unplayed:
            return "You have listened to every briefing in this feed."
        case .attention:
            return "None of your current briefings require immediate confirmation."
        }
    }
}

private struct BroadcastCardRow: View {
    let item: BroadcastItem
    let isCurrent: Bool
    let isPlaying: Bool
    let onSelect: () -> Void
    let onPlayToggle: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                Label {
                    Text("\(item.platformName) · \(item.speakerLabel)")
                        .lineLimit(1)
                } icon: {
                    Image(systemName: PlatformVisual.symbol(for: item.platform))
                }
                .font(.caption.weight(.semibold))
                .foregroundStyle(PlatformVisual.tint(for: item.platform))

                Spacer()

                if item.needsAttention {
                    Label("Attention", systemImage: "exclamationmark.triangle.fill")
                        .font(.caption2.weight(.bold))
                        .padding(.horizontal, 8)
                        .padding(.vertical, 3)
                        .background(Color.orange.opacity(0.18), in: Capsule())
                        .foregroundStyle(.orange)
                }

                if !item.isPlayed {
                    Circle()
                        .fill(Color.accentColor)
                        .frame(width: 8, height: 8)
                        .accessibilityLabel("Unplayed")
                }

                Text(PlatformVisual.relativeTimestamp(from: item.createdAt))
                    .font(.caption2)
                    .foregroundStyle(.secondary)
            }

            HStack(alignment: .top, spacing: 12) {
                Button(action: onSelect) {
                    VStack(alignment: .leading, spacing: 5) {
                        Text(item.headline)
                            .font(.headline)
                            .foregroundStyle(.primary)
                            .multilineTextAlignment(.leading)

                        if !item.lead.isEmpty {
                            Text(item.lead)
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                                .lineLimit(2)
                                .multilineTextAlignment(.leading)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Open briefing details: \(item.headline)")
                .accessibilityIdentifier("card_open_button_\(item.id)")

                Button(action: onPlayToggle) {
                    Image(systemName: isPlaying ? "pause.fill" : "play.fill")
                        .font(.system(size: 16, weight: .semibold))
                        .frame(width: 40, height: 40)
                        .background(
                            isCurrent ? Color.accentColor : Color.accentColor.opacity(0.14),
                            in: Circle()
                        )
                        .foregroundStyle(isCurrent ? .white : Color.accentColor)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(isPlaying ? "Pause \(item.headline)" : "Play \(item.headline)")
                .accessibilityIdentifier("card_play_button_\(item.id)")
            }

            HStack(spacing: 8) {
                Label(
                    item.hasPlayableAudio ? "Voice Clip" : "On-Device Speech",
                    systemImage: item.hasPlayableAudio ? "waveform" : "speaker.wave.2"
                )
                .font(.caption2.weight(.medium))
                .foregroundStyle(.secondary)

                if !item.styleTitle.isEmpty {
                    Text("·")
                        .font(.caption2)
                        .foregroundStyle(.tertiary)
                    Text(item.styleTitle)
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                }

                Spacer()

                if !item.highlights.isEmpty {
                    Text("\(item.highlights.count) highlights")
                        .font(.caption2)
                        .foregroundStyle(.tertiary)
                }
            }
        }
        .padding(14)
        .background(Color(.secondarySystemGroupedBackground), in: RoundedRectangle(cornerRadius: 16, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 16, style: .continuous)
                .strokeBorder(
                    isCurrent ? Color.accentColor.opacity(0.45) : Color.primary.opacity(0.05),
                    lineWidth: isCurrent ? 1.5 : 0.75
                )
        )
    }
}
