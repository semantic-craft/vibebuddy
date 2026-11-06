import SwiftUI

/// Playback lifecycle dot (#130): still, breathing, travelling beads or a pulse.
/// Motion is driven by `TimelineView`, so reduce-motion and hidden panels cost nothing.
struct PhaseDot: View {
    let indicator: PlaybackIndicator
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        let motion = reduceMotion ? .still : indicator.motion
        Group {
            if motion == .still {
                Self.dot(tint: color, opacity: Theme.Opacity.visible, size: Theme.Size.phaseDot)
            } else {
                TimelineView(.animation) { context in
                    animated(motion, at: context.date.timeIntervalSinceReferenceDate)
                }
            }
        }
        .frame(width: Theme.Size.phaseDotFrame, height: Theme.Size.phaseDotFrame)
        .accessibilityHidden(true)
    }

    @ViewBuilder private func animated(_ motion: PlaybackIndicator.Motion, at time: TimeInterval) -> some View {
        switch motion {
        case .breathe:
            Self.dot(tint: color, opacity: Self.breathe(time), size: Theme.Size.phaseDot)
        case .dots:
            HStack(spacing: Theme.Space.xxs) {
                ForEach(0..<3, id: \.self) { index in
                    let lift = Self.bead(time - Double(index) * Theme.Motion.dotsStagger)
                    Self.dot(tint: color, opacity: Theme.Motion.breatheFloor + (Theme.Opacity.visible - Theme.Motion.breatheFloor) * lift, size: Theme.Size.phaseDotBead)
                        .offset(y: -Theme.Motion.dotsLift * lift)
                }
            }
        case .pulse:
            let phase = Self.cycle(time, period: Theme.Motion.pulsePeriod)
            ZStack {
                Self.dot(tint: color, opacity: Theme.Motion.pulseStartOpacity * (1 - phase), size: Theme.Size.phaseDot)
                    .scaleEffect(1 + (Theme.Motion.pulseReach - 1) * phase)
                Self.dot(tint: color, opacity: Theme.Opacity.visible, size: Theme.Size.phaseDot)
            }
        case .still:
            Self.dot(tint: color, opacity: Theme.Opacity.visible, size: Theme.Size.phaseDot)
        }
    }

    private var color: Color { Self.color(indicator.tint) }

    static func color(_ tint: PlaybackIndicator.Tint) -> Color {
        switch tint {
        case .neutral: .secondary
        case .active: .accentColor
        case .pending: .secondary
        case .attention: Theme.Surface.caution
        case .failure: .red
        }
    }
    private static func dot(tint: Color, opacity: Double, size: CGFloat) -> some View {
        Circle().fill(tint).opacity(opacity).frame(width: size, height: size)
    }
    /// 0…1 position within a repeating period.
    static func cycle(_ time: TimeInterval, period: TimeInterval) -> Double {
        let value = time.truncatingRemainder(dividingBy: period) / period
        return value < 0 ? value + 1 : value
    }
    /// Opacity 1 → floor → 1 over one breathe period.
    static func breathe(_ time: TimeInterval) -> Double {
        let wave = (1 + cos(2 * .pi * cycle(time, period: Theme.Motion.breathePeriod))) / 2
        return Theme.Motion.breatheFloor + (Theme.Opacity.visible - Theme.Motion.breatheFloor) * wave
    }
    /// A bead rises in the first 30% of its period and rests otherwise.
    static func bead(_ time: TimeInterval) -> Double {
        let position = cycle(time, period: Theme.Motion.dotsPeriod)
        let window = 0.6
        guard position < window else { return 0 }
        return sin(.pi * position / window)
    }
}
