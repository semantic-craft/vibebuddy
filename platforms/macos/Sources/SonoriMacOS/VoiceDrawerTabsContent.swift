import SwiftUI

struct VoiceDrawerVoiceTab: View {
    let bridge: SonoriBridge
    let vm: LineupVoiceDrawerViewModel

    var body: some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.md) {
            VStack(spacing: CalmNativeTheme.Space.xs) {
                ForEach(vm.comboRows, id: \.field) { row in
                    VoiceDrawerComboRow(bridge: bridge, row: row, vm: vm)
                }
            }
            VoiceDrawerSlidersCard(
                bridge: bridge,
                targetSpeaker: vm.targetSpeaker,
                rateMultiplier: vm.rateMultiplier,
                volumePercent: vm.volumePercent,
                isDeepSeekVoice: vm.isDeepSeekVoice
            )
            VoiceDrawerSampleCard(bridge: bridge, vm: vm)
        }
    }
}

private struct VoiceDrawerComboRow: View {
    let bridge: SonoriBridge
    let row: ComboRowSnapshot
    let vm: LineupVoiceDrawerViewModel
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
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
                expandedBody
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
    }

    @ViewBuilder
    private var expandedBody: some View {
        switch row.field {
        case .voice:
            VoiceDrawerVoicePicker(bridge: bridge, vm: vm)
        case .persona:
            VoiceDrawerPersonaPicker(bridge: bridge, vm: vm)
        case .shape:
            VoiceDrawerShapePicker(bridge: bridge, vm: vm)
        }
    }
}

private struct VoiceDrawerVoicePicker: View {
    let bridge: SonoriBridge
    let vm: LineupVoiceDrawerViewModel

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                DebouncedTextField(
                    placeholder: "搜索服务商或音色（如 OpenAI、Marin）",
                    externalText: vm.voicePicker.searchQuery,
                    scope: vm.targetSpeaker
                ) { query in
                    bridge.send(.setDrawerVoiceSearch(query))
                }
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
    }
}

private struct VoiceDrawerPersonaPicker: View {
    let bridge: SonoriBridge
    let vm: LineupVoiceDrawerViewModel

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if vm.comboRows.first(where: { $0.field == .persona })?.isOverridden == true {
                Button("恢复默认") {
                    bridge.send(.setSpeakerPersona(speaker: vm.targetSpeaker, personaId: nil))
                }
                .controlSize(.small)
                .accessibilityIdentifier("followPersona")
            }
            ForEach(vm.styleGroups) { group in
                VStack(alignment: .leading, spacing: 4) {
                    Text(group.title)
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(.secondary)
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 6) {
                            ForEach(group.items) { chip in
                                Button(chip.title) {
                                    bridge.send(.setSpeakerPersona(speaker: vm.targetSpeaker, personaId: chip.id))
                                }
                                .buttonStyle(.plain)
                                .focusEffectDisabled()
                                .font(.system(size: 12, weight: chip.isSelected ? .semibold : .regular))
                                .padding(.horizontal, 8)
                                .padding(.vertical, 4)
                                .background(Capsule().fill(Color.primary.opacity(chip.isSelected ? 0.16 : 0.06)))
                                .overlay(Capsule().strokeBorder(Color.primary.opacity(chip.isSelected ? 0.35 : 0.0), lineWidth: 1))
                                .accessibilityValue(chip.isSelected ? "已选中" : "未选中")
                                .accessibilityAddTraits(chip.isSelected ? .isSelected : [])
                                .accessibilityIdentifier(chip.axId)
                            }
                        }
                    }
                }
            }
            DebouncedTextField(
                placeholder: "补充风格要求（例如：语调克制、先说结论）",
                externalText: vm.deliveryCue,
                scope: vm.targetSpeaker
            ) { [speaker = vm.targetSpeaker] cue in
                bridge.send(.setCustomDeliveryCue(speaker: speaker, cue: cue))
            }
            .textFieldStyle(.roundedBorder)
            .controlSize(.small)
            .accessibilityIdentifier("sonori.drawer.persona.customCue")
        }
    }
}

private struct VoiceDrawerShapePicker: View {
    let bridge: SonoriBridge
    let vm: LineupVoiceDrawerViewModel

    var body: some View {
        HStack(spacing: 6) {
            ForEach(SummaryForm.allCases, id: \.self) { form in
                let isSelected = vm.readingShape == form
                Button(form.title) {
                    bridge.send(.selectReadingShape(speaker: vm.targetSpeaker, shape: form))
                }
                .buttonStyle(.plain)
                .focusEffectDisabled()
                .font(.system(size: 11, weight: isSelected ? .semibold : .regular))
                .padding(.horizontal, 10)
                .padding(.vertical, 4)
                .background(Capsule().fill(Color.primary.opacity(isSelected ? 0.16 : 0.06)))
                .overlay(Capsule().strokeBorder(Color.primary.opacity(isSelected ? 0.35 : 0.0), lineWidth: 1))
                .accessibilityValue(isSelected ? "已选中" : "未选中")
                .accessibilityAddTraits(isSelected ? .isSelected : [])
                .accessibilityIdentifier("sonori.drawer.shape.\(form.rawValue)")
            }
        }
    }
}

private struct VoiceDrawerSampleCard: View {
    let bridge: SonoriBridge
    let vm: LineupVoiceDrawerViewModel
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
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
                bridge.send(.previewSpeaker(vm.targetSpeaker))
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
}

struct VoiceDrawerAnnounceTab: View {
    let bridge: SonoriBridge
    let vm: LineupVoiceDrawerViewModel

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Toggle(
                "静音当前说话者",
                isOn: Binding(
                    get: { vm.isMuted },
                    set: { bridge.send(.setSpeakerMuted(speaker: vm.targetSpeaker, muted: $0)) }
                )
            )
            Text("所有智能体仅在会话完成或等待你确认时播报，附带项目名并按所选播报风格呈现摘要。")
                .font(.system(size: 11))
                .foregroundStyle(.secondary)
        }
    }
}

struct VoiceDrawerSessionsTab: View {
    let items: [RecentDeliverySnapshot]
    @Environment(\.colorScheme) private var colorScheme

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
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
}

struct VoiceDrawerAdvancedTab: View {
    let bridge: SonoriBridge
    let vm: LineupVoiceDrawerViewModel

    var body: some View {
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
