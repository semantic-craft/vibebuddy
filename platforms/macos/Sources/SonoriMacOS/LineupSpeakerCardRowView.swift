import AppKit

/// Actions are bound once to the stable identity, while snapshot values can change.
final class LineupSpeakerCardRowView: SurfaceStack {
    private let brand: BrandTileView
    private let provider: BrandTileView
    private let badge = SourceBadgeView()
    private let name = heading("", 13)
    private let pinIcon = symbol("pin.fill", size: 10)
    private let excerpt = detail("", lines: 1)
    private let voiceName = label("", 12)
    private let select: ActionButton
    private let preview: ActionButton
    private let mute = SpeakerMuteSwitch()
    private var previous: LineupSpeakerCardSnapshot?

    init(_ item: LineupSpeakerCardSnapshot, bridge: SonoriBridge) {
        let speaker = item.identity
        brand = BrandTileView(spec: item.brandTile)
        provider = BrandTileView(spec: item.providerTile, size: 16)
        let title = row([badge, name, pinIcon], gap: 6)
        let lines = column([title, excerpt], gap: 3)
        let voice = row([provider, voiceName], gap: 5)
        let content = row([brand, lines, spring(), voice])
        select = rowButton(content, "", "sonori.lineup.speaker.\(speaker.source).\(speaker.sessionId)") {
            bridge.send(.selectLineupSpeaker(speaker))
        }
        preview = iconButton("play.circle", "试听 \(item.displayName)", "sonori.lineup.preview.\(speaker.sessionId)") {
            bridge.send(.previewSpeaker(speaker))
        }
        super.init(.horizontal, inset: 10)
        // Variable-length names and excerpts must never resize the shell window.
        name.setContentCompressionResistancePriority(.init(490), for: .horizontal)
        excerpt.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        voiceName.setContentCompressionResistancePriority(.init(480), for: .horizontal)
        mute.controlSize = .small
        mute.target = mute
        mute.action = #selector(SpeakerMuteSwitch.toggleMute)
        mute.changed = { bridge.send(.setSpeakerMuted(speaker: speaker, muted: $0)) }
        mute.setAccessibilityIdentifier("sonori.lineup.mute.\(speaker.sessionId)")
        setContent([select, preview, mute])
        update(item)
    }

    func update(_ item: LineupSpeakerCardSnapshot) {
        guard previous != item else { return }
        if brand.spec != item.brandTile { brand.update(item.brandTile) }
        if provider.spec != item.providerTile { provider.update(item.providerTile) }
        badge.update(item.scopeBadge, overridden: item.overridesDefaults)
        name.stringValue = item.displayName
        pinIcon.isHidden = !item.isPinned
        excerpt.stringValue = item.lastReportExcerpt ?? ""
        excerpt.isHidden = item.lastReportExcerpt == nil
        voiceName.stringValue = item.voiceChipLabel
        voiceName.toolTip = item.voiceChipLabel
        select.setAccessibilityLabel("\(item.scopeBadge)，\(item.displayName)，\(item.voiceChipLabel)")
        select.setAccessibilitySelected(item.isSelected)
        select.setAccessibilityValue(item.isSelected ? "已选中" : "未选中")
        let previewTitle = "试听 \(item.displayName)"
        preview.setAccessibilityLabel(previewTitle)
        preview.toolTip = previewTitle
        if let previous, previous.displayName != item.displayName {
            preview.image = NSImage(systemSymbolName: "play.circle", accessibilityDescription: previewTitle)
        }
        mute.state = item.isMuted ? .on : .off
        mute.setAccessibilityLabel("静音 \(item.displayName)")
        mute.setAccessibilityValue(item.isMuted ? "已静音" : "未静音")
        alphaValue = item.isMuted ? CalmNativeTheme.Opacity.mutedRow : 1
        decorate(CalmNativeTheme.Surface.card, border: item.isSelected ? .controlAccentColor : .separatorColor)
        previous = item
    }
}

private final class SpeakerMuteSwitch: NSSwitch {
    var changed: (Bool) -> Void = { _ in }
    @objc func toggleMute() { changed(state == .on) }
}
