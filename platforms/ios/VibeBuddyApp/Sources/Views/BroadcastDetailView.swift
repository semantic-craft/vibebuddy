import SwiftUI
import UIKit

struct BroadcastDetailView: View {
    @Bindable var store: BroadcastStore
    let item: BroadcastItem

    @State private var copiedScript = false

    private var liveItem: BroadcastItem {
        store.activeItems.first(where: { $0.id == item.id }) ?? item
    }

    private var isCurrentItem: Bool {
        store.player.currentItem?.id == item.id
    }

    private var isPlayingThisItem: Bool {
        isCurrentItem && store.player.isPlaying
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                headerSection
                audioControlCard
                if !liveItem.lead.isEmpty {
                    leadSection
                }
                if !liveItem.highlights.isEmpty {
                    highlightsSection
                }
                spokenScriptSection
            }
            .padding(16)
        }
        .background(Color(.systemGroupedBackground))
        .navigationTitle(liveItem.platformName)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Button {
                    store.markPlayed(liveItem.id, played: !liveItem.isPlayed)
                } label: {
                    Image(systemName: liveItem.isPlayed ? "envelope.open" : "checkmark.circle")
                }
                .accessibilityLabel(liveItem.isPlayed ? "Mark as unplayed" : "Mark as played")
                .accessibilityIdentifier("detail_toggle_played_button")
            }
        }
    }

    private var headerSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 8) {
                Label {
                    Text("\(liveItem.platformName) · \(liveItem.speakerLabel)")
                } icon: {
                    Image(systemName: PlatformVisual.symbol(for: liveItem.platform))
                }
                .font(.caption.weight(.semibold))
                .padding(.horizontal, 10)
                .padding(.vertical, 5)
                .background(PlatformVisual.tint(for: liveItem.platform).opacity(0.14), in: Capsule())
                .foregroundStyle(PlatformVisual.tint(for: liveItem.platform))

                if !liveItem.styleTitle.isEmpty {
                    Text(liveItem.styleTitle)
                        .font(.caption.weight(.medium))
                        .padding(.horizontal, 9)
                        .padding(.vertical, 5)
                        .background(Color.secondary.opacity(0.12), in: Capsule())
                        .foregroundStyle(.secondary)
                }

                Spacer()
            }

            if liveItem.needsAttention {
                Label("Time-Sensitive · Needs your confirmation on Mac", systemImage: "exclamationmark.triangle.fill")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(.orange)
                    .padding(.horizontal, 12)
                    .padding(.vertical, 8)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(Color.orange.opacity(0.14), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
            }

            Text(liveItem.headline)
                .font(.title2.weight(.bold))
                .fixedSize(horizontal: false, vertical: true)

            Text(liveItem.createdAt.formatted(date: .abbreviated, time: .shortened))
                .font(.caption)
                .foregroundStyle(.secondary)
        }
    }

    private var audioControlCard: some View {
        let player = store.player
        let currentTime = isCurrentItem ? player.currentTime : 0
        let duration = isCurrentItem ? player.duration : 0

        return VStack(spacing: 14) {
            HStack {
                Label(audioSourceDescription, systemImage: liveItem.hasPlayableAudio ? "waveform" : "speaker.wave.2")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(.secondary)
                Spacer()
                Button {
                    store.cyclePlaybackSpeed()
                } label: {
                    Text("Speed \(player.playbackSpeed.label)")
                        .font(.caption.weight(.semibold).monospacedDigit())
                        .padding(.horizontal, 10)
                        .padding(.vertical, 5)
                        .background(Color.secondary.opacity(0.14), in: Capsule())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Change playback speed, currently \(player.playbackSpeed.label)")
                .accessibilityIdentifier("detail_speed_button")
            }

            if isCurrentItem && duration > 0 && player.activeBackend == .m4aAudio {
                VStack(spacing: 4) {
                    Slider(
                        value: Binding(
                            get: { currentTime },
                            set: { player.seek(to: $0) }
                        ),
                        in: 0...max(duration, 0.1)
                    )
                    .accessibilityLabel("Audio playback position")
                    .accessibilityIdentifier("detail_progress_slider")

                    HStack {
                        Text(PlatformVisual.formattedDuration(currentTime))
                        Spacer()
                        Text(PlatformVisual.formattedDuration(duration))
                    }
                    .font(.caption2.monospacedDigit())
                    .foregroundStyle(.secondary)
                }
            }

            HStack(spacing: 24) {
                Button {
                    if let previous = store.previousQueueItem(before: liveItem.id) {
                        store.presentedDetailItem = previous
                        store.play(previous)
                    }
                } label: {
                    Image(systemName: "backward.end.fill")
                        .font(.title3)
                        .frame(width: 44, height: 44)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Previous broadcast")
                .accessibilityIdentifier("detail_previous_button")

                Button {
                    if isCurrentItem {
                        player.togglePlayPause(fallbackItem: liveItem)
                    } else {
                        store.play(liveItem)
                    }
                } label: {
                    Image(systemName: isPlayingThisItem ? "pause.fill" : "play.fill")
                        .font(.title2.weight(.semibold))
                        .frame(width: 60, height: 60)
                        .background(Color.accentColor, in: Circle())
                        .foregroundStyle(.white)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(isPlayingThisItem ? "Pause audio" : "Play audio")
                .accessibilityIdentifier("detail_play_pause_button")

                Button {
                    if let next = store.nextQueueItem(after: liveItem.id, unplayedOnly: false) {
                        store.presentedDetailItem = next
                        store.play(next)
                    }
                } label: {
                    Image(systemName: "forward.end.fill")
                        .font(.title3)
                        .frame(width: 44, height: 44)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Next broadcast")
                .accessibilityIdentifier("detail_next_button")
            }
            .frame(maxWidth: .infinity)
        }
        .padding(16)
        .background(Color(.secondarySystemGroupedBackground), in: RoundedRectangle(cornerRadius: 18, style: .continuous))
    }

    private var leadSection: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("Summary")
                .font(.caption.weight(.semibold))
                .foregroundStyle(.secondary)
                .textCase(.uppercase)

            Text(liveItem.lead)
                .font(.body)
                .foregroundStyle(.primary)
                .fixedSize(horizontal: false, vertical: true)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(16)
        .background(Color(.secondarySystemGroupedBackground), in: RoundedRectangle(cornerRadius: 16, style: .continuous))
    }

    private var highlightsSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Key Highlights")
                .font(.caption.weight(.semibold))
                .foregroundStyle(.secondary)
                .textCase(.uppercase)

            ForEach(Array(liveItem.highlights.enumerated()), id: \.offset) { _, point in
                HStack(alignment: .top, spacing: 10) {
                    Circle()
                        .fill(PlatformVisual.tint(for: liveItem.platform))
                        .frame(width: 6, height: 6)
                        .padding(.top, 7)

                    Text(point)
                        .font(.subheadline)
                        .foregroundStyle(.primary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(16)
        .background(Color(.secondarySystemGroupedBackground), in: RoundedRectangle(cornerRadius: 16, style: .continuous))
    }

    private var spokenScriptSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Text("Spoken Script")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(.secondary)
                    .textCase(.uppercase)

                Spacer()

                Button {
                    UIPasteboard.general.string = liveItem.spokenScript
                    copiedScript = true
                } label: {
                    Label(copiedScript ? "Copied" : "Copy", systemImage: copiedScript ? "checkmark" : "doc.on.doc")
                        .font(.caption.weight(.medium))
                }
                .buttonStyle(.borderless)
                .accessibilityLabel("Copy spoken script")
                .accessibilityIdentifier("detail_copy_script_button")
            }

            Text(liveItem.spokenScript)
                .font(.subheadline)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(16)
        .background(Color(.secondarySystemGroupedBackground), in: RoundedRectangle(cornerRadius: 16, style: .continuous))
    }

    private var audioSourceDescription: String {
        switch liveItem.audioSource {
        case .bundledResource:
            return "Bundled Demo M4A"
        case .cachedFile, .inlineData:
            return "Synced Mac Voice M4A"
        case .none:
            return "On-Device Speech"
        }
    }
}
