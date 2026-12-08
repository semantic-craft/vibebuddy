import SwiftUI

struct MiniRadioPlayerBar: View {
    @Bindable var store: BroadcastStore
    let onOpenCurrent: (BroadcastItem) -> Void

    var body: some View {
        let player = store.player
        Group {
            if let current = player.currentItem {
                activePlayerBar(current: current, player: player)
            } else if !store.activeItems.isEmpty {
                idleQueueBar
            }
        }
        .padding(.horizontal, 16)
        .padding(.bottom, 8)
    }

    private func activePlayerBar(current: BroadcastItem, player: BroadcastAudioPlayer) -> some View {
        VStack(spacing: 0) {
            progressHairline(currentTime: player.currentTime, duration: player.duration)
            HStack(spacing: 12) {
                Button {
                    onOpenCurrent(current)
                } label: {
                    HStack(spacing: 10) {
                        ZStack {
                            Circle()
                                .fill(PlatformVisual.tint(for: current.platform).opacity(0.16))
                                .frame(width: 36, height: 36)
                            Image(systemName: player.isPlaying ? "waveform" : PlatformVisual.symbol(for: current.platform))
                                .font(.system(size: 15, weight: .semibold))
                                .foregroundStyle(PlatformVisual.tint(for: current.platform))
                                .symbolEffect(.variableColor.iterative, isActive: player.isPlaying)
                        }

                        VStack(alignment: .leading, spacing: 2) {
                            Text(current.headline)
                                .font(.subheadline.weight(.semibold))
                                .foregroundStyle(.primary)
                                .lineLimit(1)
                            HStack(spacing: 6) {
                                Text("\(current.platformName) · \(current.speakerLabel)")
                                    .lineLimit(1)
                                if player.duration > 0 {
                                    Text("·")
                                    Text("\(PlatformVisual.formattedDuration(player.currentTime))/\(PlatformVisual.formattedDuration(player.duration))")
                                        .monospacedDigit()
                                }
                            }
                            .font(.caption)
                            .foregroundStyle(.secondary)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Open currently playing broadcast: \(current.headline)")
                .accessibilityIdentifier("mini_player_open_detail_button")

                Button {
                    store.cyclePlaybackSpeed()
                } label: {
                    Text(player.playbackSpeed.label)
                        .font(.caption.weight(.semibold).monospacedDigit())
                        .padding(.horizontal, 8)
                        .padding(.vertical, 5)
                        .background(Color.secondary.opacity(0.15), in: Capsule())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Playback speed \(player.playbackSpeed.label)")
                .accessibilityIdentifier("mini_player_speed_button")

                Button {
                    player.togglePlayPause(fallbackItem: current)
                } label: {
                    Image(systemName: player.isPlaying ? "pause.fill" : "play.fill")
                        .font(.system(size: 16, weight: .semibold))
                        .frame(width: 34, height: 34)
                        .background(Color.accentColor, in: Circle())
                        .foregroundStyle(.white)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(player.isPlaying ? "Pause broadcast" : "Play broadcast")
                .accessibilityIdentifier("mini_player_play_pause_button")

                Button {
                    player.playNext()
                } label: {
                    Image(systemName: "forward.end.fill")
                        .font(.system(size: 14, weight: .semibold))
                        .frame(width: 30, height: 30)
                        .foregroundStyle(.primary)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Next broadcast")
                .accessibilityIdentifier("mini_player_next_button")
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 10)
        }
        .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 18, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 18, style: .continuous)
                .strokeBorder(Color.primary.opacity(0.08), lineWidth: 0.75)
        )
        .shadow(color: .black.opacity(0.10), radius: 12, y: 4)
    }

    private var idleQueueBar: some View {
        HStack(spacing: 12) {
            Image(systemName: "radio.fill")
                .font(.system(size: 18, weight: .semibold))
                .foregroundStyle(Color.accentColor)
                .frame(width: 34, height: 34)
                .background(Color.accentColor.opacity(0.14), in: Circle())

            VStack(alignment: .leading, spacing: 2) {
                Text(store.unplayedCount > 0 ? "\(store.unplayedCount) Unplayed" : "All Briefings Heard")
                    .font(.subheadline.weight(.semibold))
                    .lineLimit(1)
                Text(store.isDemoMode ? "Offline M4A Audio" : "Background audio ready")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
            }

            Spacer(minLength: 8)

            Button {
                store.playUnplayedQueue()
            } label: {
                Label(store.unplayedCount > 0 ? "Play Queue" : "Replay", systemImage: "play.fill")
                    .font(.subheadline.weight(.semibold))
                    .lineLimit(1)
                    .fixedSize()
                    .padding(.horizontal, 14)
                    .padding(.vertical, 8)
                    .background(Color.accentColor, in: Capsule())
                    .foregroundStyle(.white)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(store.unplayedCount > 0 ? "Play unplayed broadcast queue" : "Replay broadcasts")
            .accessibilityIdentifier("mini_player_play_queue_button")
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
        .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 18, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 18, style: .continuous)
                .strokeBorder(Color.primary.opacity(0.08), lineWidth: 0.75)
        )
        .shadow(color: .black.opacity(0.08), radius: 10, y: 4)
    }

    private func progressHairline(currentTime: TimeInterval, duration: TimeInterval) -> some View {
        GeometryReader { proxy in
            let ratio = duration > 0 ? min(1, max(0, currentTime / duration)) : 0
            ZStack(alignment: .leading) {
                Rectangle()
                    .fill(Color.primary.opacity(0.08))
                Rectangle()
                    .fill(Color.accentColor)
                    .frame(width: proxy.size.width * ratio)
            }
        }
        .frame(height: 2.5)
        .clipShape(Capsule())
        .padding(.horizontal, 16)
    }
}
