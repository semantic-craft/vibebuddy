import AppKit

final class LineupSidebarView: SurfaceStack {
    private let bridge: SonoriBridge
    private let progress = detail("")
    private let banner: SurfaceStack
    private let allCount = detail("")
    private let allContent: SurfaceStack
    private let allButton: ActionButton
    private let sectionTitle = detail("智能体平台")
    private var rows: [PlatformRow] = []

    init(bridge: SonoriBridge) {
        self.bridge = bridge
        banner = card([
            row([heading("平台接入进度", 13), spring(), progress]),
            row([
                button("接入引导") { bridge.send(.openWindow(.onboarding)) },
                button("平台设置") { bridge.send(.openSettingsTo(tab: .platforms, platformId: nil)) }
            ])
        ])
        allContent = row([symbol("square.grid.2x2.fill"), label("全部"), spring(), allCount], inset: 8)
        allButton = rowButton(allContent, "全部", "sonori.lineup.platform.all") {
            bridge.send(.selectLineupPlatform(nil))
        }
        super.init(inset: 12)
        setContent([banner, allButton, sectionTitle])
    }

    func update(_ vm: LineupWallViewModel) {
        progress.stringValue = "\(vm.connectedPlatformCount)/\(vm.totalPlatformCount)"
        banner.isHidden = !vm.showsSetupProgressBanner
        allCount.stringValue = "\(vm.allSpeakersCount)"
        updateSelection(vm.selectedPlatformId == nil, button: allButton, background: allContent)

        if !rows.elementsEqual(vm.platforms, by: { $0.id == $1.id }) {
            let existing = Dictionary(uniqueKeysWithValues: rows.map { ($0.id, $0) })
            rows = vm.platforms.map { existing[$0.id] ?? PlatformRow($0, bridge: bridge) }
            setContent([banner, allButton, sectionTitle] + rows)
        }
        for (view, item) in zip(rows, vm.platforms) {
            view.update(item)
        }
    }
}

private final class PlatformRow: SurfaceStack {
    let id: String
    private let brand: BrandTileView
    private let name = label("", 13, .medium)
    private let link = detail("", lines: 1)
    private let count = detail("")
    private let select: ActionButton
    private let info: ActionButton
    private var previous: LineupPlatformRowSnapshot?

    init(_ item: LineupPlatformRowSnapshot, bridge: SonoriBridge) {
        let id = item.id
        self.id = id
        brand = BrandTileView(spec: item.brandTile, size: 28)
        let content = row([brand, column([name, link], gap: 2), spring(), count])
        select = rowButton(content, "", "sonori.lineup.platform.\(id)") {
            bridge.send(.selectLineupPlatform(id))
        }
        info = iconButton("info.circle", "配置 \(item.name)", "sonori.lineup.platform.info.\(id)") {
            bridge.send(.openSettingsTo(tab: .platforms, platformId: id))
        }
        super.init(.horizontal, inset: 6)
        sized(height: CalmNativeTheme.Size.lineupSidebarRowHeight)
        setContent([select, info])
    }

    func update(_ item: LineupPlatformRowSnapshot) {
        guard previous != item else { return }
        if brand.spec != item.brandTile { brand.update(item.brandTile) }
        name.stringValue = item.name
        link.stringValue = item.linkLabel
        count.stringValue = "\(item.speakerCount)"
        select.setAccessibilityLabel("\(item.name)，\(item.linkLabel)，\(item.speakerCount)")
        updateSelection(item.isSelected, button: select, background: self)
        if let previous, previous.name != item.name {
            let title = "配置 \(item.name)"
            info.setAccessibilityLabel(title)
            info.toolTip = title
            info.image = NSImage(systemSymbolName: "info.circle", accessibilityDescription: title)
        }
        previous = item
    }
}

@MainActor
private func updateSelection(_ selected: Bool, button: ActionButton, background: SurfaceStack) {
    background.decorate(selected ? NSColor.controlAccentColor.withAlphaComponent(0.15) : .clear)
    button.setAccessibilitySelected(selected)
    button.setAccessibilityValue(selected ? "已选中" : "未选中")
}
