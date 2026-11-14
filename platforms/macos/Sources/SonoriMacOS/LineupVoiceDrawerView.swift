import SwiftUI

public struct LineupVoiceDrawerViewModel: Equatable, Sendable {
    public let width: CGFloat = CalmNativeTheme.Size.voiceDrawerWidth
    public let isOpen: Bool
    public let targetSpeaker: SpeakerIdentity
    public let targetBrandTile: BrandTileSpec
    public let speakerTitle: String
    public let scopeCaption: String
    public let activeTab: DrawerTabId
    public let tabs: [DrawerTabId]
    public let expandedComboField: DrawerComboField?
    public let comboRows: [ComboRowSnapshot]
    public let voicePicker: VoicePickerSnapshot
    public let personaOptions: [PersonaChipSnapshot]
    public let deliveryCue: String
    public let readingShape: SummaryForm
    public let rateMultiplier: Double
    public let rateMultiplierText: String
    public let volumePercent: Double
    public let volumePercentText: String
    public let isMuted: Bool
    public let quickPresets: [QuickPresetCardSnapshot]
    public let sample: ComboSampleSnapshot
    public var isDeepSeekVoice: Bool { voicePicker.currentVoiceId.hasPrefix("deepseek:") }

    public init(snapshot: VoiceDrawerSnapshot) {
        let spk = snapshot.targetSpeaker ?? .platformSpeaker("codex")
        self.isOpen = snapshot.isOpen
        self.targetSpeaker = spk
        self.targetBrandTile = snapshot.targetBrandTile
        self.speakerTitle = snapshot.speakerTitle
        self.scopeCaption = snapshot.scopeCaption
        self.activeTab = snapshot.activeTab
        self.tabs = snapshot.tabs
        self.expandedComboField = snapshot.expandedComboField
        self.comboRows = snapshot.comboRows
        self.voicePicker = snapshot.voicePicker
        self.personaOptions = snapshot.personaOptions
        self.deliveryCue = snapshot.deliveryCue
        self.readingShape = snapshot.readingShape
        let rate = Double(snapshot.rateMilli) / 1000.0
        self.rateMultiplier = rate
        self.rateMultiplierText = String(format: "%.2f×", rate)
        let vol = Double(snapshot.volumeMilli) / 10.0
        self.volumePercent = vol
        self.volumePercentText = "\(snapshot.volumeMilli / 10)%"
        self.isMuted = snapshot.isMuted
        self.quickPresets = snapshot.quickPresets
        self.sample = snapshot.sample
    }
}

public struct LineupVoiceDrawerView: View {
    @ObservedObject public var bridge: SonoriBridge
    @Environment(\.colorScheme) private var colorScheme

    public init(bridge: SonoriBridge) {
        self.bridge = bridge
    }

    public var body: some View {
        let vm = LineupVoiceDrawerViewModel(snapshot: bridge.snapshot.voiceDrawer)
        VStack(alignment: .leading, spacing: 0) {
            drawerHeader(vm: vm)
            Divider().opacity(CalmNativeTheme.Opacity.border)
            ScrollView {
                VStack(alignment: .leading, spacing: CalmNativeTheme.Space.md) {
                    switch vm.activeTab {
                    case .voice:
                        voiceTabContent(vm: vm)
                    case .announce:
                        announceTabContent(vm: vm)
                    case .sessions:
                        sessionsTabContent(vm: vm)
                    case .advanced:
                        advancedTabContent(vm: vm)
                    }
                }
                .padding(CalmNativeTheme.Space.md)
            }
        }
        .frame(width: vm.width)
        .background(CalmNativeTheme.Surface.canvas(colorScheme))
        .accessibilityIdentifier("sonori.drawer")
    }

    private func drawerHeader(vm: LineupVoiceDrawerViewModel) -> some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.sm) {
            HStack(spacing: 8) {
                BrandTileView(spec: vm.targetBrandTile, size: 20)
                Text(vm.speakerTitle)
                    .font(.system(size: 13, weight: .semibold))
                    .lineLimit(1)
                Spacer()
                Button("完成") {
                    bridge.send(.closeVoiceDrawer)
                }
                .controlSize(.small)
                .accessibilityIdentifier("sonori.drawer.close")
            }
            Text(vm.scopeCaption)
                .font(.system(size: 11))
                .foregroundStyle(.secondary)
            Picker("分段", selection: Binding(get: { vm.activeTab }, set: { bridge.send(.selectDrawerTab($0)) })) {
                ForEach(vm.tabs, id: \.self) { Text($0.title).tag($0) }
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            .accessibilityIdentifier("tabs")
        }
        .padding(CalmNativeTheme.Space.md)
    }

    private func voiceTabContent(vm: LineupVoiceDrawerViewModel) -> some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.md) {
            VStack(spacing: CalmNativeTheme.Space.xs) {
                ForEach(vm.comboRows, id: \.field) { row in
                    comboAccordionRow(row: row, vm: vm)
                }
            }
            slidersCard(vm: vm)
            quickPresetsGrid(vm: vm)
            samplePreviewCard(vm: vm)
        }
    }

    private func comboAccordionRow(row: ComboRowSnapshot, vm: LineupVoiceDrawerViewModel) -> some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.sm) {
            Button {
                bridge.send(.toggleDrawerComboField(row.field))
            } label: {
                HStack(spacing: 8) {
                    Text(row.title)
                        .font(.system(size: 12, weight: .semibold))
                    Spacer()
                    Text(row.summaryLabel)
                        .font(.system(size: 11))
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                    SourceBadgeView(text: row.sourceBadge, isOverridden: row.isOverridden)
                    Image(systemName: row.isExpanded ? "chevron.up" : "chevron.down")
                        .font(.system(size: 10, weight: .semibold))
                        .foregroundStyle(.secondary)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityIdentifier(row.axToggleId)

            if row.isExpanded {
                Divider().opacity(CalmNativeTheme.Opacity.border)
                expandedComboBody(for: row.field, vm: vm)
            }
        }
        .padding(10)
        .background(
            RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg)
                .fill(CalmNativeTheme.Surface.card(colorScheme))
                .overlay(
                    RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg)
                        .strokeBorder(Color.primary.opacity(CalmNativeTheme.Opacity.border), lineWidth: 1)
                )
        )
        .accessibilityIdentifier(row.axRowId)
    }

    @ViewBuilder
    private func expandedComboBody(for field: DrawerComboField, vm: LineupVoiceDrawerViewModel) -> some View {
        switch field {
        case .voice:
            VStack(alignment: .leading, spacing: 8) {
                HStack {
                    TextField(
                        "搜索服务商或音色（如 OpenAI、Marin）",
                        text: Binding(
                            get: { vm.voicePicker.searchQuery },
                            set: { bridge.send(.setDrawerVoiceSearch($0)) }
                        )
                    )
                    .textFieldStyle(.roundedBorder)
                    .controlSize(.small)
                    if vm.voicePicker.canResetToInherited {
                        Button("恢复默认") {
                            bridge.send(.followPlatformVoice(vm.targetSpeaker))
                        }
                        .controlSize(.small)
                        .accessibilityIdentifier("followVoice")
                    }
                }
                ForEach(vm.voicePicker.items, id: \.voiceId) { item in
                    Button {
                        bridge.send(.setSpeakerVoice(speaker: vm.targetSpeaker, voiceId: item.voiceId))
                    } label: {
                        HStack(spacing: 8) {
                            BrandTileView(spec: item.providerTile, size: 20)
                            Text(item.displayName)
                                .font(.system(size: 12, weight: item.isSelected ? .semibold : .regular))
                            Spacer()
                            Text(item.language)
                                .font(.system(size: 10))
                                .foregroundStyle(.secondary)
                            if item.isSelected {
                                Image(systemName: "checkmark")
                                    .font(.system(size: 11, weight: .semibold))
                            }
                        }
                        .padding(.vertical, 3)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            }
        case .persona:
            VStack(alignment: .leading, spacing: 6) {
                if vm.comboRows.first(where: { $0.field == .persona })?.isOverridden == true {
                    Button("恢复默认") {
                        bridge.send(.setSpeakerPersona(speaker: vm.targetSpeaker, personaId: nil))
                    }
                    .controlSize(.small)
                    .accessibilityIdentifier("followPersona")
                }
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 6) {
                        ForEach(vm.personaOptions) { chip in
                            Button(chip.title) {
                                bridge.send(.setSpeakerPersona(speaker: vm.targetSpeaker, personaId: chip.id))
                            }
                            .buttonStyle(.plain)
                            .font(.system(size: 11, weight: chip.isSelected ? .semibold : .regular))
                            .padding(.horizontal, 8)
                            .padding(.vertical, 4)
                            .background(Capsule().fill(Color.primary.opacity(chip.isSelected ? 0.16 : 0.06)))
                            .accessibilityIdentifier(chip.axId)
                        }
                    }
                }
            }
        case .delivery:
            TextField(
                "自定义指令（例如：语调克制、先说结论）",
                text: Binding(
                    get: { vm.deliveryCue },
                    set: { bridge.send(.setCustomDeliveryCue(speaker: vm.targetSpeaker, cue: $0)) }
                )
            )
            .textFieldStyle(.roundedBorder)
            .controlSize(.small)
        case .shape:
            HStack(spacing: 6) {
                ForEach(SummaryForm.allCases, id: \.self) { form in
                    Button(form.title) {
                        bridge.send(.selectReadingShape(speaker: vm.targetSpeaker, shape: form))
                    }
                    .buttonStyle(.plain)
                    .font(.system(size: 11, weight: vm.readingShape == form ? .semibold : .regular))
                    .padding(.horizontal, 10)
                    .padding(.vertical, 4)
                    .background(Capsule().fill(Color.primary.opacity(vm.readingShape == form ? 0.16 : 0.06)))
                }
            }
        }
    }

    private func slidersCard(vm: LineupVoiceDrawerViewModel) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("语速").font(.system(size: 12, weight: .medium))
                Spacer()
                Text(vm.isDeepSeekVoice ? "默认语速" : vm.rateMultiplierText).font(.system(size: 11).monospacedDigit()).foregroundStyle(.secondary)
            }
            Slider(
                value: Binding(
                    get: { vm.rateMultiplier },
                    set: { bridge.send(.setSpeakerRate(speaker: vm.targetSpeaker, rateMilli: UInt16(($0 * 1000).rounded()))) }
                ),
                in: 0.5...1.5
            )
            .accessibilityIdentifier("rate")
            .disabled(vm.isDeepSeekVoice)
            if vm.isDeepSeekVoice {
                Text("DeepSeek 自动识别语种，暂不支持调节语速、音高或演绎。")
                    .font(.system(size: 13))
                    .foregroundStyle(.secondary)
            }
            HStack {
                Text("音量").font(.system(size: 12, weight: .medium))
                Spacer()
                Text(vm.volumePercentText).font(.system(size: 11).monospacedDigit()).foregroundStyle(.secondary)
            }
            Slider(
                value: Binding(
                    get: { vm.volumePercent },
                    set: { bridge.send(.setSpeakerVolume(speaker: vm.targetSpeaker, volumeMilli: UInt16(($0 * 10).rounded()))) }
                ),
                in: 0...100
            )
            .accessibilityIdentifier("volume")
        }
        .padding(10)
        .background(RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg).fill(CalmNativeTheme.Surface.card(colorScheme)))
    }

    private func quickPresetsGrid(vm: LineupVoiceDrawerViewModel) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("快捷预设")
                .font(.system(size: 11, weight: .semibold))
                .foregroundStyle(.secondary)
            LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 8) {
                ForEach(vm.quickPresets, id: \.id) { card in
                    VStack(alignment: .leading, spacing: 4) {
                        HStack {
                            Text(card.title)
                                .font(.system(size: 12, weight: .semibold))
                            Spacer()
                            Button("填入") {
                                bridge.send(.applyQuickPreset(speaker: vm.targetSpeaker, preset: card.id))
                            }
                            .buttonStyle(.plain)
                            .font(.system(size: 10, weight: .semibold))
                            .padding(.horizontal, 6)
                            .padding(.vertical, 2)
                            .background(Capsule().fill(Color.primary.opacity(0.10)))
                            .accessibilityIdentifier(card.axId)
                        }
                        Text(card.subtitle)
                            .font(.system(size: 10))
                            .foregroundStyle(.secondary)
                            .lineLimit(2)
                    }
                    .padding(8)
                    .background(
                        RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.base)
                            .fill(CalmNativeTheme.Surface.card(colorScheme))
                    )
                }
            }
        }
    }

    private func samplePreviewCard(vm: LineupVoiceDrawerViewModel) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("试听与示例")
                    .font(.system(size: 11, weight: .semibold))
                    .foregroundStyle(.secondary)
                Spacer()
                Text("\(vm.sample.charCount) 字")
                    .font(.system(size: 10).monospacedDigit())
                    .foregroundStyle(.secondary)
            }
            Text(vm.sample.sampleText)
                .font(.system(size: 12))
            Text(vm.sample.synthesisInstruction)
                .font(.system(size: 10, design: .monospaced))
                .foregroundStyle(.secondary)
            Button("试听当前组合") {
                bridge.send(.previewAnnouncementSample)
            }
            .controlSize(.small)
            .accessibilityIdentifier(vm.sample.axPreviewId)
        }
        .padding(10)
        .background(
            RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg)
                .fill(CalmNativeTheme.Surface.card(colorScheme))
        )
    }

    private func announceTabContent(vm: LineupVoiceDrawerViewModel) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            Toggle(
                "静音当前说话者",
                isOn: Binding(
                    get: { vm.isMuted },
                    set: { bridge.send(.setSpeakerMuted(speaker: vm.targetSpeaker, muted: $0)) }
                )
            )
            Text("所有智能体仅在会话完成或等待你确认时播报，附带项目名并以两句话内的新闻摘要呈现。")
                .font(.system(size: 11))
                .foregroundStyle(.secondary)
        }
    }

    private func sessionsTabContent(vm: LineupVoiceDrawerViewModel) -> some View {
        let items = bridge.snapshot.recentDeliveries.filter { $0.speaker.source == vm.targetSpeaker.source }
        return VStack(alignment: .leading, spacing: 8) {
            if items.isEmpty {
                Text("暂无该平台会话播报记录")
                    .font(.system(size: 12))
                    .foregroundStyle(.secondary)
            } else {
                ForEach(items) { item in
                    VStack(alignment: .leading, spacing: 2) {
                        Text(item.speakerLabel).font(.system(size: 12, weight: .semibold))
                        Text(item.bodyExcerpt).font(.system(size: 11)).foregroundStyle(.secondary)
                    }
                    .padding(8)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(RoundedRectangle(cornerRadius: 6).fill(CalmNativeTheme.Surface.card(colorScheme)))
                }
            }
        }
    }

    private func advancedTabContent(vm: LineupVoiceDrawerViewModel) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("来源标识：\(vm.targetSpeaker.source)")
                .font(.system(size: 11, design: .monospaced))
            Text("会话标识：\(vm.targetSpeaker.sessionId)")
                .font(.system(size: 11, design: .monospaced))
            Button("恢复平台默认配置") {
                bridge.send(.followPlatformVoice(vm.targetSpeaker))
            }
            .controlSize(.small)
            .accessibilityIdentifier("inheritance")
        }
    }
}
