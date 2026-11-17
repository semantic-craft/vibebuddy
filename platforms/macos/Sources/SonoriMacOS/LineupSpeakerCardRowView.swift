import SwiftUI

struct LineupSpeakerCardRowView: View, Equatable {
    let card: LineupSpeakerCardSnapshot
    let colorScheme: ColorScheme
    let onSelect: () -> Void
    let onPreview: () -> Void
    let onToggleMute: (Bool) -> Void

    nonisolated static func == (lhs: Self, rhs: Self) -> Bool {
        lhs.card == rhs.card && lhs.colorScheme == rhs.colorScheme
    }

    var body: some View {
        HStack(spacing: CalmNativeTheme.Space.md) {
            Button(action: onSelect) {
                HStack(spacing: 10) {
                    BrandTileView(spec: card.brandTile, size: 20)
                    VStack(alignment: .leading, spacing: 3) {
                        HStack(spacing: 6) {
                            SourceBadgeView(text: card.scopeBadge, isOverridden: card.overridesDefaults)
                            Text(card.displayName)
                                .font(.system(size: 13, weight: .semibold))
                                .lineLimit(1)
                            if card.isPinned {
                                Image(systemName: "pin.fill")
                                    .font(.system(size: 10))
                                    .foregroundStyle(.secondary)
                            }
                        }
                        if let excerpt = card.lastReportExcerpt {
                            Text(excerpt)
                                .font(.system(size: 11))
                                .foregroundStyle(.secondary)
                                .lineLimit(1)
                        }
                    }
                    Spacer()
                    HStack(spacing: 6) {
                        BrandTileView(spec: card.providerTile, size: 16)
                        Text(card.voiceChipLabel)
                            .font(.system(size: 11))
                            .lineLimit(1)
                    }
                    .padding(.horizontal, 8)
                    .padding(.vertical, 4)
                    .background(
                        Capsule()
                            .strokeBorder(Color.primary.opacity(CalmNativeTheme.Opacity.border), lineWidth: 1)
                    )
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)

            Button(action: onPreview) {
                Image(systemName: "play.circle")
                    .font(.system(size: 14))
            }
            .buttonStyle(.plain)
            .accessibilityLabel("试听 \(card.displayName)")
            .accessibilityIdentifier("sonori.lineup.preview.\(card.identity.sessionId)")

            LineupMuteSwitch(
                displayName: card.displayName,
                isMuted: card.isMuted,
                sessionId: card.identity.sessionId,
                onToggle: onToggleMute
            )
        }
        .padding(10)
        .opacity(card.isMuted ? CalmNativeTheme.Opacity.mutedRow : 1.0)
        .background(
            RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg)
                .fill(CalmNativeTheme.Surface.card(colorScheme))
                .overlay(
                    RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg)
                        .strokeBorder(
                            Color.primary.opacity(
                                card.isSelected ? CalmNativeTheme.Opacity.selected * 2.2 : CalmNativeTheme.Opacity.border
                            ),
                            lineWidth: card.isSelected ? 1.5 : 1
                        )
                )
        )
    }
}

private struct LineupMuteSwitch: View {
    let displayName: String
    let isMuted: Bool
    let sessionId: String
    let onToggle: (Bool) -> Void

    var body: some View {
        Button {
            onToggle(!isMuted)
        } label: {
            Capsule(style: .continuous)
                .fill(isMuted ? Color.accentColor : Color.primary.opacity(0.18))
                .frame(width: 28, height: 16)
                .overlay(alignment: isMuted ? .trailing : .leading) {
                    Circle()
                        .fill(Color.white)
                        .frame(width: 12, height: 12)
                        .padding(2)
                }
                .frame(minWidth: 28, minHeight: 28)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .focusEffectDisabled()
        .accessibilityLabel("静音 \(displayName)")
        .accessibilityValue(isMuted ? "已静音" : "未静音")
        .accessibilityIdentifier("sonori.lineup.mute.\(sessionId)")
    }
}
