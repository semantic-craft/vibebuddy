import AppKit

/// A tab belongs to one speaker. Replacing it on target change flushes edits
/// through the closures bound to the previous identity.
final class VoiceDrawerVoiceTab: SurfaceStack {
    private let bridge: SonoriBridge
    private var previous: LineupVoiceDrawerViewModel?
    private var combos: [DrawerComboField: SurfaceStack] = [:]
    private var sliders: VoiceDrawerSlidersCard?
    private var sample: NSView?
    private var searchRow: SurfaceStack?
    private var query: DebouncedTextField?
    private var cue: DebouncedTextField?
    private let results = SurfaceStack(gap: 4)

    init(bridge: SonoriBridge) {
        self.bridge = bridge
        super.init(gap: 12)
    }

    func render(_ vm: LineupVoiceDrawerViewModel) {
        let bridge = self.bridge
        var sections: [NSView] = []
        for item in vm.comboRows {
            let section = combos[item.field] ?? card([])
            combos[item.field] = section
            let old = previous?.comboRows.first { $0.field == item.field }
            var children: [NSView] = []
            if old == item, let existing = section.arrangedSubviews.first {
                children.append(existing)
            } else {
                let content = row([
                    heading(item.title, 13), spring(), detail(item.summaryLabel, lines: 1),
                    sourceBadge(item.sourceBadge, overridden: item.isOverridden),
                    symbol(item.isExpanded ? "chevron.up" : "chevron.down", size: 10)
                ], gap: 5)
                let button = rowButton(content, "\(item.title)，\(item.summaryLabel)，\(item.sourceBadge)", item.axToggleId) {
                    bridge.send(.toggleDrawerComboField(item.field))
                }
                button.setAccessibilityValue(item.isExpanded ? "已展开" : "已折叠")
                children.append(button)
            }
            if item.isExpanded {
                switch item.field {
                case .voice: children += voicePicker(vm)
                case .persona: children += personaPicker(vm, overridden: item.isOverridden)
                case .shape: children.append(shapePicker(vm))
                }
            }
            section.setContent(children)
            sections.append(section)
        }
        if previous?.isDeepSeekVoice != vm.isDeepSeekVoice {
            sliders = VoiceDrawerSlidersCard(bridge: bridge, vm: vm)
        }
        sliders?.sync(vm)
        if let sliders { sections.append(sliders) }
        if previous?.sample != vm.sample {
            let instruction = detail(vm.sample.synthesisInstruction)
            instruction.font = .monospacedSystemFont(ofSize: 12, weight: .regular)
            sample = card([
                row([heading("试听与示例", 13), spring(), detail("\(vm.sample.charCount) 字")]),
                label(vm.sample.sampleText, lines: 0), instruction,
                button("试听当前组合", vm.sample.axPreviewId) { bridge.send(.previewSpeaker(vm.targetSpeaker)) }
            ])
        }
        if let sample { sections.append(sample) }
        previous = vm
        setContent(sections)
    }

    private func voicePicker(_ vm: LineupVoiceDrawerViewModel) -> [NSView] {
        let bridge = self.bridge
        let picker = vm.voicePicker
        let field = query ?? DebouncedTextField("搜索服务商或音色（如 OpenAI、Marin）", picker.searchQuery,
                                                "sonori.drawer.voice.search") { bridge.send(.setDrawerVoiceSearch($0)) }
        query = field
        field.sync(picker.searchQuery)
        let bar = searchRow ?? SurfaceStack(.horizontal)
        searchRow = bar
        var controls: [NSView] = [field]
        if picker.canResetToInherited {
            controls.append(button("恢复默认", "followVoice") { bridge.send(.followPlatformVoice(vm.targetSpeaker)) })
        }
        bar.setContent(controls)
        if previous?.voicePicker.items != picker.items || previous?.expandedComboField != .voice {
            results.setContent(picker.items.map { item in
                voiceChoice(item, selected: item.isSelected, id: "sonori.drawer.voice.\(item.voiceId)") {
                    bridge.send(.setSpeakerVoice(speaker: vm.targetSpeaker, voiceId: item.voiceId))
                }
            })
        }
        return [bar, results]
    }

    private func personaPicker(_ vm: LineupVoiceDrawerViewModel, overridden: Bool) -> [NSView] {
        let bridge = self.bridge
        let speaker = vm.targetSpeaker
        var views: [NSView] = []
        if overridden {
            views.append(button("恢复默认", "followPersona") {
                bridge.send(.setSpeakerPersona(speaker: speaker, personaId: nil))
            })
        }
        for group in vm.styleGroups {
            views.append(heading(group.title, 13))
            views.append(chipStrip(group.items) { bridge.send(.setSpeakerPersona(speaker: speaker, personaId: $0)) })
        }
        let field = cue ?? DebouncedTextField("补充风格要求（例如：语调克制、先说结论）", vm.deliveryCue,
                                               "sonori.drawer.persona.customCue") {
            bridge.send(.setCustomDeliveryCue(speaker: speaker, cue: $0))
        }
        cue = field
        field.sync(vm.deliveryCue)
        return views + [field]
    }

    private func shapePicker(_ vm: LineupVoiceDrawerViewModel) -> NSView {
        let bridge = self.bridge
        return row(SummaryForm.allCases.map { form in
            chip(form.title, "sonori.drawer.shape.\(form.rawValue)", selected: vm.readingShape == form) {
                bridge.send(.selectReadingShape(speaker: vm.targetSpeaker, shape: form))
            }
        }, equal: true)
    }
}

@MainActor
func voiceChoice(_ item: VoiceCatalogItemSnapshot, selected: Bool, id: String,
                 action: @escaping () -> Void) -> NSView {
    var parts: [NSView] = [BrandTileView(spec: item.providerTile), label(item.displayName, 13, selected ? .semibold : .regular),
                           spring(), detail(item.language, lines: 1)]
    if selected { parts.append(symbol("checkmark.circle.fill", color: .controlAccentColor)) }
    let content = row(parts, inset: 4)
    if selected { content.decorate(NSColor.controlAccentColor.withAlphaComponent(0.12)) }
    return rowButton(content, "\(item.displayName)，\(item.language)", id, selected: selected, action: action)
}

@MainActor
func chipStrip(_ items: [PersonaChipSnapshot], select: @escaping (String) -> Void) -> NSView {
    scrolling(row(items.map { item in
        chip(item.title, item.axId, selected: item.isSelected) { select(item.id) }
    }, gap: 6), horizontal: true).sized(height: 32)
}
