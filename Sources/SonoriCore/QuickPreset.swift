import Foundation
import SonoriAudio

/// The four things a speaker's combination is made of (#264): who talks (persona), how the
/// summary is shaped (content style, a global preference), whose voice (voice), how it performs (delivery).
public enum ComboField: String, Codable, CaseIterable, Sendable {
    case persona, shape, voice, delivery
    public var label: String { switch self { case .persona: "人设"; case .shape: "播报内容"; case .voice: "音色"; case .delivery: "演绎" } }
}

/// Where one field of the combination comes from, for the badge next to it.
public enum ComboSource: Equatable, Sendable {
    /// Still what the named quick preset filled in.
    case preset(String)
    /// Filled in by a preset, then changed on its own.
    case edited
    /// Follows another setting (#320): the global persona, the persona's own delivery, the platform voice.
    case inherited
    /// Chosen on this speaker, from no card.
    case custom
}

/// A quick preset is a one-time form fill: it writes the fields it lists and nothing else, and
/// every field stays editable afterwards. Persona cards come from the persona library; the one
/// shape-only card changes just the content style.
public struct QuickPreset: Identifiable, Equatable, Sendable {
    public let id: String
    public let name: String
    public let description: String
    /// The persona it fills in, with its recommended voice and 「跟随人设」 delivery.
    public let persona: String?
    /// The content style it fills in (global).
    public let shape: ContentStyle?
    public static let actionID = "shape.action"
    public var fields: [ComboField] {
        var result: [ComboField] = []
        if persona != nil { result += [.persona, .voice, .delivery] }
        if shape != nil { result.append(.shape) }
        return result
    }
    /// Every persona the library knows, then the shape-only 「行动优先」 card.
    public static func catalog(personas: PersonaCatalog) -> [QuickPreset] {
        personas.personas.map { QuickPreset(id: $0.id, name: $0.name, description: $0.description, persona: $0.id, shape: nil) }
            + [QuickPreset(id: actionID, name: ContentStyle.action.label, description: "只改播报内容：第一句就是你下一步能做的事", persona: nil, shape: .action)]
    }
    /// The one shape-only card; its origin shows next to 播报内容 whichever card owns the title.
    public static var shapeCard: QuickPreset { catalog(personas: .empty).last! }
    public static func named(_ id: String?, personas: PersonaCatalog) -> QuickPreset? {
        guard let id else { return nil }
        return catalog(personas: personas).first { $0.id == id }
    }
}

/// What applying a preset to one speaker would do, field by field. The confirmation block shows
/// exactly this and `InboxStore.applyQuickPreset` writes exactly this.
public struct QuickPresetPlan: Equatable, Sendable {
    public struct Item: Equatable, Sendable {
        public let field: ComboField
        /// What the speaker has now, as shown.
        public let before: String
        /// What the preset fills in; nil keeps `before`.
        public let after: String?
        /// Why a field is kept (no recommended voice for this vendor, language mismatch).
        public let note: String?
        public var changes: Bool { after != nil }
    }
    public let preset: QuickPreset
    public let items: [Item]
    /// The recommended voice the plan applies, when the persona has one for the speaker's vendor.
    public let voice: LineupVoice?
    public var changedFields: [ComboField] { items.filter(\.changes).map(\.field) }
    public init(preset: QuickPreset, items: [Item], voice: LineupVoice?) { self.preset = preset; self.items = items; self.voice = voice }
}

extension AgentProfile {
    /// How `field` reads next to its selector: from the card that filled it, edited since, or the
    /// speaker's own. `globalShape` is nil while this speaker reads the original. The shape is a
    /// global preference, so a value other than what the card filled in counts as edited wherever
    /// it was changed; the shape card keeps its origin under a persona card's title and vice versa.
    public func comboSource(_ field: ComboField, preset: QuickPreset?, globalShape: ContentStyle?) -> ComboSource {
        guard let preset, preset.id == presetID, (presetFields ?? preset.fields).contains(field) else { return inherits(field) ? .inherited : .custom }
        if (presetEdits ?? []).contains(field) { return .edited }
        if field == .shape {
            let card = preset.shape == nil ? QuickPreset.shapeCard : preset
            guard let globalShape, let shape = card.shape else { return .custom }
            return shape == globalShape ? .preset(card.name) : .edited
        }
        return .preset(preset.name)
    }
    /// Whether `field` follows another setting instead of a choice made here (#320): the persona
    /// the global one, a project speaker's voice its platform. The shape is a global preference,
    /// a platform speaker's voice is the platform default itself, and a delivery of nil already
    /// reads 「跟随人设」 where it is shown.
    public func inherits(_ field: ComboField) -> Bool {
        switch field {
        case .persona: voice.style == nil
        case .voice: !id.isPlatformSpeaker && !overridesVoice
        case .delivery, .shape: false
        }
    }
    /// The 「当前组合」 title: the preset's name, 「X（已改 N 项）」, or 「自定组合」.
    public func comboTitle(preset: QuickPreset?, globalShape: ContentStyle?) -> String {
        guard let preset, preset.id == presetID else { return "自定组合" }
        let edited = ComboField.allCases.filter { comboSource($0, preset: preset, globalShape: globalShape) == .edited }.count
        return edited == 0 ? preset.name : "\(preset.name)（已改 \(edited) 项）"
    }
}

@MainActor extension InboxStore {
    /// The voice `persona` recommends for the vendor `voice` uses, as a lineup entry, or nil when
    /// it has none, the speaker reads another language, or the vendor is the system.
    public func recommendedVoice(of persona: Persona, like voice: VoiceProfile, reading: ReadingSettings) -> LineupVoice? {
        guard let provider = VoiceProvider(rawValue: voice.provider), let bound = persona.voices[provider] else { return nil }
        if provider == .qwen, snapshot.voiceProviderSettings?["qwen"]?.qwenUseIntl == true { return nil }
        let entry = LineupVoice(provider: provider.rawValue, voiceID: bound.voice,
                                name: VoiceCatalog.voices(.readAloud, provider).first { $0.id == bound.voice }?.name ?? bound.voice,
                                language: "zh-CN", model: bound.model.isEmpty ? nil : bound.model)
        guard reading.language.accepts(entry.language, provider: entry.provider) else { return nil }
        return entry
    }

    /// What applying `preset` to `profile` would change, with the names the drawer shows.
    public func quickPresetPlan(_ preset: QuickPreset, for profile: AgentProfile, voiceName: (AgentProfile) -> String) -> QuickPresetPlan {
        let resolved = resolvedProfile(profile)
        let reading = resolved.reading ?? inheritedReading(for: profile.id.source)
        let globalName = personas[snapshot.persona]?.name ?? "标准"
        var items: [QuickPresetPlan.Item] = []
        var voice: LineupVoice?
        let currentPersona = resolved.voice.style == nil ? "跟随全局（\(globalName)）" : personas[resolved.voice.style]?.name ?? resolved.voice.style ?? ""
        let currentShape = reading.summary ? contentStyle.configuration.style.label : "读原文"
        let currentVoice = voiceName(resolved)
        let currentDelivery = resolved.voice.delivery == DeliveryPreset.customID ? "自定义指令" : DeliveryCatalog[resolved.voice.delivery]?.name ?? "跟随人设"
        let persona = preset.persona.flatMap { personas[$0] }
        if let persona {
            items.append(.init(field: .persona, before: currentPersona, after: persona.name, note: nil))
        } else {
            items.append(.init(field: .persona, before: currentPersona, after: nil, note: nil))
        }
        if let shape = preset.shape {
            items.append(.init(field: .shape, before: currentShape, after: shape.label, note: "全局偏好：所有读摘要的说话者一起变"))
        } else {
            items.append(.init(field: .shape, before: currentShape, after: nil, note: nil))
        }
        if let persona {
            if let recommended = recommendedVoice(of: persona, like: resolved.voice.binding(resolved.catalogVoice), reading: reading) {
                voice = recommended
                items.append(.init(field: .voice, before: currentVoice, after: recommended.name, note: "人设文件推荐的音色，会固定给这个说话者"))
            } else {
                let vendor = VoiceProvider(rawValue: resolved.voice.provider)?.display ?? (resolved.voice.provider == "system" ? "系统声音" : resolved.voice.provider)
                let why = reading.language.accepts("zh-CN", provider: resolved.voice.provider) ? "没有给 \(vendor) 推荐音色" : "推荐音色是中文的，这个说话者读\(reading.language.label)"
                items.append(.init(field: .voice, before: currentVoice, after: nil, note: "「\(persona.name)」\(why)"))
            }
            items.append(.init(field: .delivery, before: currentDelivery, after: "跟随人设", note: nil))
        } else {
            items.append(.init(field: .voice, before: currentVoice, after: nil, note: nil))
            items.append(.init(field: .delivery, before: currentDelivery, after: nil, note: nil))
        }
        return QuickPresetPlan(preset: preset, items: items, voice: voice)
    }

    /// Writes exactly the plan's changed fields and remembers the preset as the speaker's origin;
    /// everything else (reading, rule, prefix, rate, the other three fields of a shape-only preset) stays.
    public func applyQuickPreset(_ plan: QuickPresetPlan, to identity: AgentIdentity) throws {
        guard let profile = snapshot.agents.first(where: { $0.id == identity }) else { throw InboxFailure.missingAgent }
        let changed = Set(plan.changedFields)
        var updated = profile
        if updated.overridesDefaults == nil { updated.overridesDefaults = profile.overridesVoice }
        let resolved = resolvedProfile(profile)
        if changed.contains(.shape), resolved.reading?.summary == false {
            var reading = resolved.reading ?? ReadingSettings(); reading.summary = true; updated.reading = reading
        }
        // The voice first: binding it starts from the resolved voice, which would reset the two fields below.
        if changed.contains(.voice), let voice = plan.voice {
            updated.voice = resolved.voice
            Self.assign(voice, to: &updated)
        }
        if changed.contains(.persona) { updated.voice.style = plan.preset.persona }
        if changed.contains(.delivery) { updated.voice.delivery = nil; updated.voice.deliveryCue = nil }
        // A persona card and the shape card fill different fields: applying one keeps what the
        // other filled, and the persona card owns the title.
        let previous = QuickPreset.named(profile.presetID, personas: personas)
        let keepsPersonaCard = plan.preset.persona == nil && previous?.persona != nil
        let keepsShapeCard = plan.preset.persona != nil && (profile.presetFields ?? []).contains(.shape) && !changed.contains(.shape)
        updated.presetID = keepsPersonaCard ? profile.presetID : plan.preset.id
        updated.presetFields = keepsPersonaCard ? Array(Set((profile.presetFields ?? []) + plan.changedFields)).sorted { $0.rawValue < $1.rawValue }
            : plan.changedFields + (keepsShapeCard ? [.shape] : [])
        updated.presetEdits = keepsPersonaCard ? (profile.presetEdits ?? []).filter { !changed.contains($0) } : []
        // The global preference first: if it cannot be written nothing else changes; the profile
        // write is the last step, so a failure there leaves at most a shape the badge shows as edited.
        if changed.contains(.shape), let shape = plan.preset.shape {
            var configuration = contentStyle.configuration; configuration.style = shape
            try contentStyle.save(configuration)
        }
        try save(updated)
    }

    /// Records that `field` was changed on its own after a preset; a speaker without a preset keeps none.
    func markComboEdit(_ field: ComboField, in profile: inout AgentProfile) {
        guard profile.presetID != nil else { return }
        var edits = profile.presetEdits ?? []
        if !edits.contains(field) { edits.append(field) }
        profile.presetEdits = edits
    }
}
