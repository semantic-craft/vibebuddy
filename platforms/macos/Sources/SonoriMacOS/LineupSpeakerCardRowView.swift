import AppKit

@MainActor
func speakerRow(_ item: LineupSpeakerCardSnapshot, bridge: SonoriBridge) -> NSView {
    let speaker = item.identity
    // Variable-length names and excerpts must never resize the shell window.
    let name = heading(item.displayName, 13)
    name.setContentCompressionResistancePriority(.init(490), for: .horizontal)
    var title: [NSView] = [
        sourceBadge(item.scopeBadge, overridden: item.overridesDefaults),
        name
    ]
    if item.isPinned { title.append(symbol("pin.fill", size: 10)) }
    var lines: [NSView] = [row(title, gap: 6)]
    if let excerpt = item.lastReportExcerpt {
        let text = detail(excerpt, lines: 1)
        text.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        lines.append(text)
    }
    let voiceName = label(item.voiceChipLabel, 12)
    voiceName.toolTip = item.voiceChipLabel
    voiceName.setContentCompressionResistancePriority(.init(480), for: .horizontal)
    let voice = row([BrandTileView(spec: item.providerTile, size: 16), voiceName], gap: 5)
    let content = row([BrandTileView(spec: item.brandTile), column(lines, gap: 3), spring(), voice])
    let select = rowButton(content, "\(item.scopeBadge)，\(item.displayName)，\(item.voiceChipLabel)",
                           "sonori.lineup.speaker.\(speaker.source).\(speaker.sessionId)", selected: item.isSelected) {
        bridge.send(.selectLineupSpeaker(speaker))
    }
    let preview = iconButton("play.circle", "试听 \(item.displayName)", "sonori.lineup.preview.\(speaker.sessionId)") {
        bridge.send(.previewSpeaker(speaker))
    }
    let mute = SpeakerMuteSwitch()
    mute.controlSize = .small
    mute.state = item.isMuted ? .on : .off
    mute.target = mute
    mute.action = #selector(SpeakerMuteSwitch.toggleMute)
    mute.changed = { bridge.send(.setSpeakerMuted(speaker: speaker, muted: $0)) }
    mute.setAccessibilityLabel("静音 \(item.displayName)")
    mute.setAccessibilityIdentifier("sonori.lineup.mute.\(speaker.sessionId)")
    mute.setAccessibilityValue(item.isMuted ? "已静音" : "未静音")
    let line = row([select, preview, mute], inset: 10)
    line.alphaValue = item.isMuted ? CalmNativeTheme.Opacity.mutedRow : 1
    line.decorate(CalmNativeTheme.Surface.card, border: item.isSelected ? .controlAccentColor : .separatorColor)
    return line
}

private final class SpeakerMuteSwitch: NSSwitch {
    var changed: (Bool) -> Void = { _ in }
    @objc func toggleMute() { changed(state == .on) }
}
