import SwiftUI

public struct BulletinSettingsSection: View {
    @ObservedObject public var bridge: SonoriBridge
    public let settings: BulletinSettingsSnapshot

    public init(bridge: SonoriBridge, settings: BulletinSettingsSnapshot) {
        self.bridge = bridge; self.settings = settings
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.sm) {
            Divider().padding(.vertical, 4)
            Text("静音简报与屏幕便签").font(.system(size: 15, weight: .semibold))
            Picker("播报模式", selection: Binding(get: { settings.mode }, set: { bridge.send(.setBroadcastMode($0)) })) {
                ForEach(BroadcastMode.allCases, id: \.self) { Text($0.title).tag($0) }
            }
            .pickerStyle(.segmented).accessibilityIdentifier("sonori.settings.announce.broadcastMode")

            Picker("展现位置", selection: Binding(get: { settings.surface }, set: { bridge.send(.setBulletinSurface($0)) })) {
                ForEach(BulletinSurface.allCases, id: \.self) { Text($0.title).tag($0) }
            }
            .pickerStyle(.segmented).accessibilityIdentifier("sonori.settings.announce.bulletinSurface")

            if settings.surface == .cornerStack {
                HStack(spacing: 6) {
                    Text("停靠角落").font(.system(size: 13)).foregroundStyle(.secondary)
                    Spacer()
                    ForEach(ScreenCorner.allCases, id: \.self) { corner in
                        let sel = settings.anchor == .preset(corner: corner)
                        Button(corner.title) { bridge.send(.setBulletinAnchor(.preset(corner: corner))) }
                            .controlSize(.regular).font(.system(size: 13, weight: sel ? .semibold : .regular))
                    }
                }
            }

            Picker("同屏便签上限", selection: Binding(get: { settings.capacity }, set: { bridge.send(.setBulletinCapacity($0)) })) {
                ForEach(BulletinCapacity.allCases, id: \.self) { Text($0.title).tag($0) }
            }
            .pickerStyle(.segmented).accessibilityIdentifier("sonori.settings.announce.bulletinCapacity")

            HStack(spacing: 6) {
                ForEach(settings.styleChips) { chip in
                    Button(chip.title) { bridge.send(.setBulletinStyle(preset: chip.preset, prompt: settings.stylePrompt)) }
                        .controlSize(.regular).font(.system(size: 13, weight: chip.isSelected ? .semibold : .regular))
                }
            }
            .accessibilityIdentifier("sonori.settings.announce.bulletinStyle")

            TextField(
                "自定义新闻电报文风提示词（例如：先列风险与待拍板事项）",
                text: Binding(get: { settings.stylePrompt }, set: { bridge.send(.setBulletinStyle(preset: .custom, prompt: $0)) })
            )
            .textFieldStyle(.roundedBorder).accessibilityIdentifier("sonori.settings.announce.bulletinPrompt")
        }
    }
}
