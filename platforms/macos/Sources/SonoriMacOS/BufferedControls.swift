import AppKit
import SwiftUI

@MainActor
public final class ThrottledSliderModel: ObservableObject {
    @Published public private(set) var value: Double
    private var lastCommitted: Double
    private var isEditing = false
    private var pendingCommit: ((Double) -> Void)?
    private var throttleTask: Task<Void, Never>?
    private let intervalNs: UInt64

    public init(initialValue: Double, intervalNs: UInt64 = 80_000_000) {
        self.value = initialValue
        self.lastCommitted = initialValue
        self.intervalNs = intervalNs
    }

    public func setDraft(_ nextValue: Double, commit: @escaping @MainActor (Double) -> Void) {
        value = nextValue
        pendingCommit = commit
        if !isEditing {
            flush()
            return
        }
        guard throttleTask == nil else { return }
        let interval = intervalNs
        throttleTask = Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: interval)
            guard let self, !Task.isCancelled else { return }
            self.throttleTask = nil
            self.commitIfDirty()
        }
    }

    public func setEditing(_ editing: Bool) {
        isEditing = editing
        if !editing { flush() }
    }

    public func syncExternal(_ external: Double, scopeChanged: Bool) {
        if scopeChanged {
            flush()
            pendingCommit = nil
            value = external
            lastCommitted = external
        } else if !isEditing && throttleTask == nil && abs(value - external) > 1e-9 {
            value = external
            lastCommitted = external
        }
    }

    public func flush() {
        isEditing = false
        throttleTask?.cancel()
        throttleTask = nil
        commitIfDirty()
    }

    private func commitIfDirty() {
        guard abs(value - lastCommitted) > 1e-9 else { return }
        lastCommitted = value
        pendingCommit?(value)
    }
}

@MainActor
public struct VoiceDrawerSlidersCard: View {
    public let bridge: SonoriBridge
    public let targetSpeaker: SpeakerIdentity
    public let rateMultiplier: Double
    public let volumePercent: Double
    public let isDeepSeekVoice: Bool
    @StateObject private var rateModel: ThrottledSliderModel
    @StateObject private var volumeModel: ThrottledSliderModel
    @Environment(\.colorScheme) private var colorScheme

    public init(bridge: SonoriBridge, targetSpeaker: SpeakerIdentity, rateMultiplier: Double, volumePercent: Double, isDeepSeekVoice: Bool) {
        self.bridge = bridge
        self.targetSpeaker = targetSpeaker
        self.rateMultiplier = rateMultiplier
        self.volumePercent = volumePercent
        self.isDeepSeekVoice = isDeepSeekVoice
        _rateModel = StateObject(wrappedValue: ThrottledSliderModel(initialValue: rateMultiplier))
        _volumeModel = StateObject(wrappedValue: ThrottledSliderModel(initialValue: volumePercent))
    }

    public var body: some View {
        let volumeMilli = UInt16(max(0, min(1000, (volumeModel.value * 10).rounded())))
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("语速").font(.system(size: 12, weight: .medium))
                Spacer()
                Text(isDeepSeekVoice ? "默认语速" : String(format: "%.2f×", rateModel.value))
                    .font(.system(size: 11).monospacedDigit())
                    .foregroundStyle(.secondary)
            }
            Slider(
                value: Binding(
                    get: { rateModel.value },
                    set: { next in
                        let speaker = targetSpeaker
                        rateModel.setDraft(next) { val in
                            bridge.send(.setSpeakerRate(speaker: speaker, rateMilli: UInt16(max(0, (val * 1000).rounded()))))
                        }
                    }
                ),
                in: 0.5...1.5,
                onEditingChanged: { rateModel.setEditing($0) }
            )
            .accessibilityIdentifier("rate")
            .disabled(isDeepSeekVoice)
            if isDeepSeekVoice {
                Text("DeepSeek 自动识别语种，暂不支持调节语速或音高。")
                    .font(.system(size: 13))
                    .foregroundStyle(.secondary)
            }
            HStack {
                Text("音量").font(.system(size: 12, weight: .medium))
                Spacer()
                Text("\(volumeMilli / 10)%")
                    .font(.system(size: 11).monospacedDigit())
                    .foregroundStyle(.secondary)
            }
            Slider(
                value: Binding(
                    get: { volumeModel.value },
                    set: { next in
                        let speaker = targetSpeaker
                        volumeModel.setDraft(next) { val in
                            bridge.send(.setSpeakerVolume(speaker: speaker, volumeMilli: UInt16(max(0, (val * 10).rounded()))))
                        }
                    }
                ),
                in: 0...100,
                onEditingChanged: { volumeModel.setEditing($0) }
            )
            .accessibilityIdentifier("volume")
        }
        .padding(10)
        .background(RoundedRectangle(cornerRadius: CalmNativeTheme.Radius.lg).fill(CalmNativeTheme.Surface.card(colorScheme)))
        .onAppear {
            rateModel.syncExternal(rateMultiplier, scopeChanged: false)
            volumeModel.syncExternal(volumePercent, scopeChanged: false)
        }
        .onChange(of: targetSpeaker) { _, _ in
            rateModel.syncExternal(rateMultiplier, scopeChanged: true)
            volumeModel.syncExternal(volumePercent, scopeChanged: true)
        }
        .onChange(of: rateMultiplier) { _, next in rateModel.syncExternal(next, scopeChanged: false) }
        .onChange(of: volumePercent) { _, next in volumeModel.syncExternal(next, scopeChanged: false) }
        .onDisappear { rateModel.flush(); volumeModel.flush() }
    }
}

@MainActor
public final class DebouncedTextModel: ObservableObject {
    @Published public var text: String
    private var lastDispatched: String
    private var lastExternal: String
    private var deferredExternal: String?
    private var pendingCommit: ((String) -> Void)?
    private var debounceTask: Task<Void, Never>?
    private let delayNs: UInt64
    private let isComposing: @MainActor () -> Bool

    public var hasPendingEdit: Bool { debounceTask != nil }

    public init(initialText: String, delayNs: UInt64 = 150_000_000, isComposing: @escaping @MainActor () -> Bool = { false }) {
        self.text = initialText
        self.lastDispatched = initialText
        self.lastExternal = initialText
        self.delayNs = delayNs
        self.isComposing = isComposing
    }

    public func updateDraft(_ nextText: String, commit: @escaping @MainActor (String) -> Void) {
        if nextText == lastDispatched {
            debounceTask?.cancel()
            debounceTask = nil
            pendingCommit = nil
            if let deferred = deferredExternal {
                deferredExternal = nil
                text = deferred
                lastDispatched = deferred
                lastExternal = deferred
            } else {
                text = nextText
            }
            return
        }
        text = nextText
        pendingCommit = commit
        debounceTask?.cancel()
        let delay = delayNs
        debounceTask = Task { @MainActor [weak self] in
            while let self {
                try? await Task.sleep(nanoseconds: delay)
                guard !Task.isCancelled else { return }
                if self.isComposing() { continue }
                self.debounceTask = nil
                self.commitIfDirty()
                return
            }
        }
    }

    public func flush() {
        debounceTask?.cancel()
        debounceTask = nil
        commitIfDirty()
    }

    public func adoptAsDispatched() {
        debounceTask?.cancel()
        debounceTask = nil
        pendingCommit = nil
        deferredExternal = nil
        lastDispatched = text
    }

    private func commitIfDirty() {
        deferredExternal = nil
        guard text != lastDispatched else { return }
        let committed = text
        lastDispatched = committed
        pendingCommit?(committed)
    }

    public func syncExternal(_ external: String, scopeChanged: Bool) {
        if scopeChanged {
            flush()
            pendingCommit = nil
            deferredExternal = nil
            text = external
            lastDispatched = external
            lastExternal = external
            return
        }
        if external == lastDispatched {
            lastExternal = external
            deferredExternal = nil
            return
        }
        if hasPendingEdit && external != lastExternal {
            lastExternal = external
            if isComposing() {
                deferredExternal = external
            } else {
                debounceTask?.cancel()
                debounceTask = nil
                pendingCommit = nil
                deferredExternal = nil
                text = external
                lastDispatched = external
            }
            return
        }
        if !hasPendingEdit {
            lastExternal = external
            if isComposing() {
                deferredExternal = external
            } else {
                deferredExternal = nil
                text = external
                lastDispatched = external
            }
        }
    }
}

@MainActor
private func activeWindowHasMarkedText() -> Bool {
    (NSApp?.keyWindow?.firstResponder as? NSTextView)?.hasMarkedText() == true
}

@MainActor
public struct DebouncedTextField<Scope: Equatable>: View {
    private let placeholder: String
    private let externalText: String
    private let scope: Scope
    private let onCommit: @MainActor (String) -> Void
    @StateObject private var model: DebouncedTextModel

    public init(placeholder: String, externalText: String, scope: Scope, delayNs: UInt64 = 150_000_000, onCommit: @escaping @MainActor (String) -> Void) {
        self.placeholder = placeholder
        self.externalText = externalText
        self.scope = scope
        self.onCommit = onCommit
        _model = StateObject(wrappedValue: DebouncedTextModel(initialText: externalText, delayNs: delayNs, isComposing: activeWindowHasMarkedText))
    }

    public var body: some View {
        TextField(placeholder, text: Binding(get: { model.text }, set: { model.updateDraft($0, commit: onCommit) }))
            .onAppear { model.syncExternal(externalText, scopeChanged: false) }
            .onChange(of: scope) { _, _ in model.syncExternal(externalText, scopeChanged: true) }
            .onChange(of: externalText) { _, next in model.syncExternal(next, scopeChanged: false) }
            .onSubmit { model.flush() }
            .onDisappear { model.flush() }
    }
}

@MainActor
public struct AnnouncePrefixControls: View {
    public let bridge: SonoriBridge
    public let prefixMode: PrefixMode
    public let customPrefix: String
    @StateObject private var model: DebouncedTextModel

    public init(bridge: SonoriBridge, prefixMode: PrefixMode, customPrefix: String) {
        self.bridge = bridge
        self.prefixMode = prefixMode
        self.customPrefix = customPrefix
        _model = StateObject(wrappedValue: DebouncedTextModel(initialText: customPrefix, isComposing: activeWindowHasMarkedText))
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: CalmNativeTheme.Space.sm) {
            Picker("播报前缀", selection: Binding(
                get: { prefixMode },
                set: { newMode in
                    model.adoptAsDispatched()
                    bridge.send(.setPrefixMode(mode: newMode, customPrefix: model.text))
                }
            )) {
                ForEach(PrefixMode.allCases, id: \.self) { Text($0.rawValue).tag($0) }
            }
            .pickerStyle(.segmented)
            TextField("自定义前缀文案", text: Binding(
                get: { model.text },
                set: { next in
                    model.updateDraft(next) { committed in
                        bridge.send(.setPrefixMode(mode: bridge.snapshot.settings.announce.prefixMode, customPrefix: committed))
                    }
                }
            ))
            .textFieldStyle(.roundedBorder)
            .accessibilityIdentifier("sonori.settings.announce.customPrefix")
        }
        .onAppear { model.syncExternal(customPrefix, scopeChanged: false) }
        .onChange(of: customPrefix) { _, next in model.syncExternal(next, scopeChanged: false) }
        .onSubmit { model.flush() }
        .onDisappear { model.flush() }
    }
}
