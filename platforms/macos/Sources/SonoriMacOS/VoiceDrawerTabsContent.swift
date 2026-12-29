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
    private var personaStrips: [StyleCategory: PersonaChipStrip] = [:]
    private var cue: DebouncedTextField?
    private var cueObserver: BridgeObserverToken?
    private var cueScope: (overridden: Bool, selection: String?)?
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

    private func syncCue(_ vm: LineupVoiceDrawerViewModel) {
        let scope = vm.personaScope
        if let cueScope, cueScope != scope {
            cue?.discardDraft(replacingWith: vm.deliveryCue)
        } else {
            cue?.sync(vm.deliveryCue)
        }
        cueScope = scope
    }

    private func cueField(_ vm: LineupVoiceDrawerViewModel) -> DebouncedTextField {
        if let cue { return cue }
        let bridge = self.bridge
        let speaker = vm.targetSpeaker
        let field = DebouncedTextField("补充风格要求（例如：语调克制、先说结论）", vm.deliveryCue,
                                       "sonori.drawer.persona.customCue") {
            bridge.send(.setCustomDeliveryCue(speaker: speaker, cue: $0))
        }
        cue = field
        // A reset can be followed by window teardown before the next render.
        // Observe it synchronously, but keep edits bound to the original speaker.
        cueObserver = bridge.observeSnapshots { [weak self] snapshot in
            guard snapshot.voiceDrawer.targetSpeaker == speaker, let self else { return }
            self.syncCue(self.bridge.voiceDrawerStore.value.viewModel)
        }
        return field
    }

    private func personaPicker(_ vm: LineupVoiceDrawerViewModel, overridden: Bool) -> [NSView] {
        let bridge = self.bridge
        let speaker = vm.targetSpeaker
        let field = cueField(vm)
        syncCue(vm)
        var views: [NSView] = []
        if overridden {
            views.append(button("恢复默认", "followPersona") {
                // Cancel before dispatch: the next render may be later than the debounce.
                field.discardDraft(replacingWith: vm.deliveryCue)
                bridge.send(.setSpeakerPersona(speaker: speaker, personaId: nil))
            })
        }
        for group in vm.styleGroups {
            views.append(heading(group.title, 13))
            let strip = personaStrips[group.category] ?? PersonaChipStrip { id in
                bridge.send(.setSpeakerPersona(speaker: speaker, personaId: id))
            }
            personaStrips[group.category] = strip
            strip.update(group.items)
            views.append(strip.scroll)
        }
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

private extension LineupVoiceDrawerViewModel {
    var personaScope: (overridden: Bool, selection: String?) {
        let overridden = comboRows.first { $0.field == .persona }?.isOverridden ?? false
        return (overridden, styleGroups.lazy.flatMap(\.items).first(where: \.isSelected)?.id)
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
final class PersonaChipStrip {
    private let chips = SurfaceStack(.horizontal, gap: 6)
    private let select: (String) -> Void
    private var previous: [PersonaChipSnapshot]?
    let scroll: NSScrollView

    init(select: @escaping (String) -> Void) {
        self.select = select
        scroll = scrolling(chips, horizontal: true).sized(height: 32)
    }

    func update(_ items: [PersonaChipSnapshot]) {
        guard previous != items else { return }
        previous = items
        let clip = scroll.contentView
        let offset = clip.bounds.minX
        chips.setContent(items.map { [select] item in
            chip(item.title, item.axId, selected: item.isSelected) { select(item.id) }
        })
        guard offset > 0 else { return }
        scroll.layoutSubtreeIfNeeded()
        let maxOffset = max(0, clip.documentRect.width - clip.bounds.width)
        clip.scroll(to: NSPoint(x: min(offset, maxOffset), y: 0))
        scroll.reflectScrolledClipView(clip)
    }
}
