import AppKit
import Observation

@MainActor
@Observable
public final class DebouncedTextModel {
    public var text: String
    @ObservationIgnored private var lastDispatched: String
    @ObservationIgnored private var lastExternal: String
    @ObservationIgnored private var deferredExternal: String?
    @ObservationIgnored private var pendingCommit: ((String) -> Void)?
    @ObservationIgnored private(set) var debounceTask: Task<Void, Never>?
    @ObservationIgnored var waitForDelay: @MainActor (UInt64) async -> Void = {
        try? await Task.sleep(nanoseconds: $0)
    }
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
        let wait = waitForDelay
        debounceTask = Task { @MainActor [weak self] in
            while let self {
                await wait(delay)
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

    func discardDraft(replacingWith external: String) {
        text = external
        adoptAsDispatched()
        lastExternal = external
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
            discardDraft(replacingWith: external)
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
                discardDraft(replacingWith: external)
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

final class DebouncedTextField: NSTextField, NSTextFieldDelegate {
    private(set) lazy var model = DebouncedTextModel(initialText: stringValue) { [weak self] in
        (self?.currentEditor() as? NSTextView)?.hasMarkedText() == true
    }
    private let commit: (String) -> Void

    init(_ placeholder: String, _ text: String, _ id: String, commit: @escaping (String) -> Void) {
        self.commit = commit
        super.init(frame: .zero)
        placeholderString = placeholder
        stringValue = text
        bezelStyle = .roundedBezel
        usesSingleLineMode = true
        delegate = self
        setAccessibilityLabel(placeholder)
        setAccessibilityIdentifier(id)
        setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        target = self
        action = #selector(submit)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    func sync(_ text: String) {
        model.syncExternal(text, scopeChanged: false)
        if stringValue != model.text { stringValue = model.text }
    }

    func discardDraft(replacingWith text: String) {
        model.discardDraft(replacingWith: text)
        if stringValue != text { stringValue = text }
    }

    func controlTextDidChange(_ notification: Notification) {
        model.updateDraft(stringValue, commit: commit)
    }

    @objc private func submit() { model.flush() }

    override func viewWillMove(toWindow newWindow: NSWindow?) {
        if newWindow == nil { model.flush() }
        super.viewWillMove(toWindow: newWindow)
    }
}

public final class AnnouncePrefixControls: SurfaceStack {
    private let field: DebouncedTextField
    private let picker: NSSegmentedControl

    public init(bridge: SonoriBridge, prefixMode: PrefixMode, customPrefix: String) {
        field = DebouncedTextField("自定义前缀文案", customPrefix, "sonori.settings.announce.customPrefix") { text in
            bridge.send(.setPrefixMode(mode: bridge.snapshot.settings.announce.prefixMode, customPrefix: text))
        }
        picker = segments("播报前缀", PrefixMode.allCases, prefixMode, "sonori.settings.announce.prefixMode",
                          titleFor: \.title) { [field] next in
            field.model.adoptAsDispatched()
            bridge.send(.setPrefixMode(mode: next, customPrefix: field.model.text))
        }
        super.init()
        setContent([picker, field])
    }

    func sync(_ mode: PrefixMode, _ prefix: String) {
        field.sync(prefix)
        picker.selectedSegment = PrefixMode.allCases.firstIndex(of: mode) ?? -1
    }
}
