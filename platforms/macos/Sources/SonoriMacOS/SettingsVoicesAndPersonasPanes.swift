import AppKit

/// Keep the draft in a secure field owned by the active editor only.
final class CredentialEditor: SurfaceStack {
    private let field = NSSecureTextField()
    private let error = label("", color: .systemRed, lines: 0)
    private let provider: VoiceProviderId
    private let bridge: SonoriBridge
    private let completion: () -> Void

    init(bridge: SonoriBridge, provider: VoiceProviderId, title: String, errorID: String,
         canDelete: Bool = true, completion: @escaping () -> Void) {
        self.bridge = bridge
        self.provider = provider
        self.completion = completion
        super.init(gap: 4)
        field.placeholderString = "输入 \(title) API Key"
        field.setAccessibilityLabel("\(title) API Key")
        field.bezelStyle = .roundedBezel
        field.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        error.setAccessibilityIdentifier(errorID)
        var items: [NSView] = [field, button("保存") { [weak self] in self?.save() }]
        if canDelete { items.append(button("删除") { [weak self] in self?.delete() }) }
        setContent([row(items)])
    }

    private func save() { performAction(.saveVoiceKey(provider: provider, secret: field.stringValue)) }
    func delete() { performAction(.deleteVoiceKey(provider: provider)) }

    private func performAction(_ action: HostCredentialAction) {
        do {
            try bridge.dispatchCredentialAction(action)
            field.stringValue = ""
            completion()
        } catch {
            self.error.stringValue = error.localizedDescription
            if let controls = arrangedSubviews.first { setContent([controls, self.error]) }
        }
    }
}

final class VoicesSettingsPane: SurfaceStack {
    private let bridge: SonoriBridge
    private let triage: GeminiDecisionTriageBar
    private var editor: CredentialEditor?
    private var editing: VoiceProviderId?
    private var sections: [VoiceProviderId: SurfaceStack] = [:]

    init(bridge: SonoriBridge) {
        self.bridge = bridge
        triage = GeminiDecisionTriageBar(bridge: bridge)
        super.init(gap: 12)
    }

    func render(_ voices: VoicesSettingsSnapshot, bulletin: BulletinSettingsSnapshot) {
        let bridge = self.bridge
        let engine = choices("摘要引擎", SummaryProvider.allCases, voices.summaryProvider, titleFor: \.title) {
            bridge.send(.selectSummaryProvider($0))
        }
        let form = choices("默认形态", SummaryForm.allCases, voices.summaryForm, titleFor: \.title) {
            bridge.send(.selectSummaryForm($0))
        }
        triage.render(bulletin)
        var views: [NSView] = [heading("语音服务商与摘要"), row([engine, form, spring()], gap: 16), triage]
        let retries = voices.providers.filter { $0.primaryAction == .retryRead }
        if retries.count > 1, let first = retries.first {
            views.append(card([
                row([symbol("key.fill", color: CalmNativeTheme.Surface.caution), heading("钥匙串密钥待迁入或重新授权", 13),
                     spring(), button("一键迁入 / 重新读取全部密钥", "vibebuddy.settings.voices.migrateAll") {
                         bridge.send(.triggerVoiceProviderAction(provider: first.provider, action: .retryRead))
                     }]),
                detail("批准一次系统钥匙串弹窗即可恢复密钥包中的云端服务商（最多等待 60 秒完成密码或触控 ID 验证）。")
            ]))
        }
        setContent(views + voices.providers.map(providerCard))
    }

    private func edit(_ item: ProviderRowSnapshot?) {
        editing = item?.provider
        editor = item.map {
            CredentialEditor(bridge: bridge, provider: $0.provider, title: $0.brandTile.label,
                             errorID: "sonori.settings.voices.keyError.\($0.slug)") { [weak self] in self?.edit(nil) }
        }
        let settings = bridge.settingsStore.value.settings
        render(settings.voices, bulletin: settings.announce.bulletin)
    }

    private func providerCard(_ item: ProviderRowSnapshot) -> NSView {
        let bridge = self.bridge
        var info: [NSView] = [heading(item.brandTile.label, 13), detail("\(item.statusText) · 默认音色 \(item.defaultVoiceId)")]
        if let error = item.lastError, !error.isEmpty {
            info.append(label(error, color: .systemRed, lines: 0, id: "sonori.settings.voices.error.\(item.slug)"))
        }
        var line: [NSView] = [BrandTileView(spec: item.brandTile, size: 28), column(info, gap: 2), spring()]
        if item.primaryAction == .retryRead {
            line.append(button("重新读取", "sonori.settings.voices.retry.\(item.slug)") {
                bridge.send(.triggerVoiceProviderAction(provider: item.provider, action: .retryRead))
            })
        }
        line.append(button("试听") { bridge.send(.triggerVoiceProviderAction(provider: item.provider, action: .test)) })
        let active = editing == item.provider
        if item.requiresApiKey {
            line.append(button(active ? "收起密钥" : "配置密钥", "sonori.settings.voices.key.\(item.slug)") { [weak self] in
                self?.edit(active ? nil : item)
            })
        }
        var parts: [NSView] = [row(line)]
        if active, let editor { parts.append(editor) }
        if item.provider == .deepseek {
            parts.append(detail("同一密钥用于语音、摘要与简报。音色可选海星（女声）或暗潮（男声），自动识别语种；语速与音高暂不支持。"))
        }
        let section = sections[item.provider] ?? card([])
        sections[item.provider] = section
        section.setContent(parts)
        return section
    }
}

@MainActor
func personaSettings(_ personas: PersonasSettingsSnapshot, bridge: SonoriBridge) -> [NSView] {
    var views: [NSView] = [heading("播报风格"), detail("纪实文体决定客观体裁，角色口吻赋予鲜明人设；同一风格同时驱动语音口播与屏幕便签。")]
    for group in personas.styleGroups {
        views += [heading(group.title, 15), detail(group.subtitle)]
        for item in group.items {
            let preview = button("试听", "sonori.settings.persona.preview.\(item.id)") { bridge.send(.previewPersona(item.id)) }
            preview.setAccessibilityLabel("试听\(item.title)")
            let select = button(item.isSelected ? "已启用" : "设为全局", "sonori.settings.persona.\(item.id)") {
                bridge.send(.setGlobalPersona(item.id == "standard" ? nil : item.id))
            }
            select.setAccessibilityValue(item.isSelected ? "已启用" : "未启用")
            let info = column([heading(item.title, 13), detail(item.subtitle)], gap: 4)
            views.append(card([row([info, spring(), preview, select])]))
        }
    }
    return views + [heading("全局补充风格要求", 13)]
}
