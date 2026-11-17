import AppKit
import Observation
import SwiftUI

@MainActor
@Observable
public final class DebouncedTextModel {
    public var text: String
    @ObservationIgnored private var lastDispatched: String
    @ObservationIgnored private var lastExternal: String
    @ObservationIgnored private var deferredExternal: String?
    @ObservationIgnored private var pendingCommit: ((String) -> Void)?
    @ObservationIgnored private var debounceTask: Task<Void, Never>?
    @ObservationIgnored private let delayNs: UInt64
    @ObservationIgnored private let isComposing: @MainActor () -> Bool

    public var hasPendingEdit: Bool { debounceTask != nil }

    public init(
        initialText: String,
        delayNs: UInt64 = 150_000_000,
        isComposing: @escaping @MainActor () -> Bool = { false }
    ) {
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
    @State private var model: DebouncedTextModel

    public init(
        placeholder: String,
        externalText: String,
        scope: Scope,
        delayNs: UInt64 = 150_000_000,
        onCommit: @escaping @MainActor (String) -> Void
    ) {
        self.placeholder = placeholder
        self.externalText = externalText
        self.scope = scope
        self.onCommit = onCommit
        _model = State(initialValue: DebouncedTextModel(initialText: externalText, delayNs: delayNs, isComposing: activeWindowHasMarkedText))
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
    @State private var model: DebouncedTextModel

    public init(bridge: SonoriBridge, prefixMode: PrefixMode, customPrefix: String) {
        self.bridge = bridge
        self.prefixMode = prefixMode
        self.customPrefix = customPrefix
        _model = State(initialValue: DebouncedTextModel(initialText: customPrefix, isComposing: activeWindowHasMarkedText))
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
                ForEach(PrefixMode.allCases, id: \.self) { Text($0.title).tag($0) }
            }
            .pickerStyle(.segmented)
            .accessibilityIdentifier("sonori.settings.announce.prefixMode")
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
