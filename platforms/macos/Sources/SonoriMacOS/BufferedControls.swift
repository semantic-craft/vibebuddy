import Observation
import SwiftUI

@MainActor
@Observable
public final class ThrottledSliderModel {
    public private(set) var value: Double
    @ObservationIgnored private var lastCommitted: Double
    @ObservationIgnored private var isEditing = false
    @ObservationIgnored private var pendingCommit: ((Double) -> Void)?
    @ObservationIgnored private var throttleTask: Task<Void, Never>?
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
    @State private var rateModel: ThrottledSliderModel
    @State private var volumeModel: ThrottledSliderModel
    @Environment(\.colorScheme) private var colorScheme

    public init(
        bridge: SonoriBridge,
        targetSpeaker: SpeakerIdentity,
        rateMultiplier: Double,
        volumePercent: Double,
        isDeepSeekVoice: Bool
    ) {
        self.bridge = bridge
        self.targetSpeaker = targetSpeaker
        self.rateMultiplier = rateMultiplier
        self.volumePercent = volumePercent
        self.isDeepSeekVoice = isDeepSeekVoice
        _rateModel = State(initialValue: ThrottledSliderModel(initialValue: rateMultiplier))
        _volumeModel = State(initialValue: ThrottledSliderModel(initialValue: volumePercent))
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
