import AppKit

@MainActor
func lineupSidebar(bridge: SonoriBridge, vm: LineupWallViewModel) -> [NSView] {
    var views: [NSView] = []
    if vm.showsSetupProgressBanner {
        views.append(card([
            row([heading("平台接入进度", 13), spring(), detail("\(vm.connectedPlatformCount)/\(vm.totalPlatformCount)")]),
            row([
                button("接入引导") { bridge.send(.openWindow(.onboarding)) },
                button("平台设置") { bridge.send(.openSettingsTo(tab: .platforms, platformId: nil)) }
            ])
        ]))
    }
    let all = row([symbol("square.grid.2x2.fill"), label("全部"), spring(), detail("\(vm.allSpeakersCount)")], inset: 8)
    if vm.selectedPlatformId == nil { all.decorate(NSColor.controlAccentColor.withAlphaComponent(0.15)) }
    views.append(rowButton(all, "全部", "sonori.lineup.platform.all", selected: vm.selectedPlatformId == nil) {
        bridge.send(.selectLineupPlatform(nil))
    })
    views.append(detail("智能体平台"))
    for item in vm.platforms {
        let title = column([label(item.name, 13, .medium), detail(item.linkLabel, lines: 1)], gap: 2)
        let content = row([BrandTileView(spec: item.brandTile, size: 28), title, spring(), detail("\(item.speakerCount)")])
        let select = rowButton(content, "\(item.name)，\(item.linkLabel)，\(item.speakerCount)",
                               "sonori.lineup.platform.\(item.id)", selected: item.isSelected) {
            bridge.send(.selectLineupPlatform(item.id))
        }
        let info = iconButton("info.circle", "配置 \(item.name)", "sonori.lineup.platform.info.\(item.id)") {
            bridge.send(.openSettingsTo(tab: .platforms, platformId: item.id))
        }
        let line = row([select, info], inset: 6).sized(height: CalmNativeTheme.Size.lineupSidebarRowHeight)
        if item.isSelected { line.decorate(NSColor.controlAccentColor.withAlphaComponent(0.15)) }
        views.append(line)
    }
    return views
}
