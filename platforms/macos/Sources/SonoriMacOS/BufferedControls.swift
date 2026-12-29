import Observation
import AppKit

@MainActor
@Observable
public final class ThrottledSliderModel {
    public private(set) var value: Double
    @ObservationIgnored private var lastCommitted: Double
    @ObservationIgnored private var isEditing = false
    @ObservationIgnored private var pendingCommit: ((Double) -> Void)?
    @ObservationIgnored private(set) var throttleTask: Task<Void, Never>?
    @ObservationIgnored var waitForDelay: @MainActor (UInt64) async -> Void = {
        try? await Task.sleep(nanoseconds: $0)
    }
    @ObservationIgnored private let intervalNs: UInt64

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
        let wait = waitForDelay
        throttleTask = Task { @MainActor [weak self] in
            await wait(interval)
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

private final class BufferedSlider: NSSlider {
    let model: ThrottledSliderModel
    let readout = detail("", lines: 1)
    var format: (Double) -> String
    private let commit: (Double) -> Void

    init(_ name: String, id: String, value: Double, range: ClosedRange<Double>,
         format: @escaping (Double) -> String, commit: @escaping (Double) -> Void) {
        self.model = ThrottledSliderModel(initialValue: value)
        self.format = format
        self.commit = commit
        super.init(frame: .zero)
        minValue = range.lowerBound
        maxValue = range.upperBound
        target = self
        action = #selector(slide)
        isContinuous = true
        setAccessibilityIdentifier(id)
        setAccessibilityLabel(name)
        sync(value)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    func sync(_ value: Double) {
        model.syncExternal(value, scopeChanged: false)
        doubleValue = model.value
        readout.stringValue = format(model.value)
    }

    override func mouseDown(with event: NSEvent) {
        model.setEditing(true)
        defer { model.setEditing(false) }
        super.mouseDown(with: event)
    }

    @objc private func slide() {
        readout.stringValue = format(doubleValue)
        model.setDraft(doubleValue, commit: commit)
    }

    override func viewWillMove(toWindow newWindow: NSWindow?) {
        if newWindow == nil { model.flush() }
        super.viewWillMove(toWindow: newWindow)
    }
}

final class VoiceDrawerSlidersCard: SurfaceStack {
    private let rate: BufferedSlider
    private let volume: BufferedSlider

    init(bridge: SonoriBridge, vm: LineupVoiceDrawerViewModel) {
        let speaker = vm.targetSpeaker
        rate = BufferedSlider("语速", id: "rate", value: vm.rateMultiplier, range: 0.5...1.5,
                              format: { String(format: "%.2f×", $0) }) { value in
            bridge.send(.setSpeakerRate(speaker: speaker, rateMilli: UInt16((value * 1000).rounded())))
        }
        volume = BufferedSlider("音量", id: "volume", value: vm.volumePercent, range: 0...100,
                                format: { "\(Int(($0 * 10).rounded()) / 10)%" }) { value in
            bridge.send(.setSpeakerVolume(speaker: speaker, volumeMilli: UInt16((value * 10).rounded())))
        }
        super.init(inset: 10, fill: CalmNativeTheme.Surface.card, radius: 8)
        var views: [NSView] = [row([label("语速"), spring(), rate.readout]), rate]
        if vm.isDeepSeekVoice {
            rate.isEnabled = false
            rate.format = { _ in "默认语速" }
            views.append(detail("DeepSeek 自动识别语种，暂不支持调节语速或音高。"))
        }
        setContent(views + [row([label("音量"), spring(), volume.readout]), volume])
        sync(vm)
    }

    func sync(_ vm: LineupVoiceDrawerViewModel) {
        rate.sync(vm.rateMultiplier)
        volume.sync(vm.volumePercent)
    }
}
