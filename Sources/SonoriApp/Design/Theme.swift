import SwiftUI

/// DESIGN-SPEC: GB spacing, radii and feedback; system typography and semantic colors.
enum Theme {
    enum Font {
        static let menuCount = SwiftUI.Font.system(size: Size.menuCount, weight: .semibold).monospacedDigit()
        static let body = SwiftUI.Font.body
        static let emphasis = SwiftUI.Font.body.weight(.medium)
        static let headline = SwiftUI.Font.headline
        static let section = SwiftUI.Font.title3
        static let title = SwiftUI.Font.title2
        // macOS caption/footnote are 10pt. Subheadline is the 11pt metadata floor.
        static let meta = SwiftUI.Font.subheadline
        static let mono = SwiftUI.Font.body.monospaced()
        static let icon = SwiftUI.Font.system(size: Size.icon)
        // Direction A (Calm Native): semibold row titles and tile glyphs.
        static let rowTitle = SwiftUI.Font.body.weight(.semibold)
        static let tileSymbol = SwiftUI.Font.system(size: Size.icon, weight: .semibold)
    }
    enum Space {
        static let none: CGFloat = 0, xxs: CGFloat = 2, xs: CGFloat = 4, sm: CGFloat = 8
        static let md: CGFloat = 12, lg: CGFloat = 16, xl: CGFloat = 20, xxl: CGFloat = 24
    }
    enum Radius {
        static let sm: CGFloat = 4, base: CGFloat = 6, lg: CGFloat = 8, xl: CGFloat = 12
        /// Brand tiles round at a quarter of their side, like the macOS app-icon grid.
        static let tileRatio: CGFloat = 0.25
    }
    enum Size {
        // S9 sidebar width reserves body text plus a 28pt action (inferred).
        // S6 existing split-view and picker geometry (product layout, inferred).
        static let lineupSidebarMin: CGFloat = 260, lineupSidebarIdeal: CGFloat = 280, lineupSidebarMax: CGFloat = 300
        static let lineupContentMin: CGFloat = 360, lineupFilterWidth: CGFloat = 200
        static let inspectorMin: CGFloat = 320, inspectorIdeal: CGFloat = 380, inspectorMax: CGFloat = 440
        static let voiceListHeight: CGFloat = 220, presetWidth: CGFloat = 520
        // S8 preview fits all shared components without clipping (inferred).
        static let designPreviewHeight: CGFloat = 560
        static let hitMin: CGFloat = 28, row: CGFloat = 32, rowCompact: CGFloat = 28
        static let icon: CGFloat = 16, avatar: CGFloat = 24
        // Direction A: 28pt brand tile column, 20pt inline provider tile, 52pt two-line sidebar row.
        static let tile: CGFloat = 28, tileInline: CGFloat = 20, markRatio: CGFloat = 0.62
        static let sidebarRow: CGFloat = 52, statusDot: CGFloat = 6
        static let phaseDot: CGFloat = 8, phaseDotBead: CGFloat = 4, phaseDotFrame: CGFloat = 16
        // Lineup trailing time column fits "暂无回报" and "12 分钟前" at meta size.
        static let lineupTimeColumn: CGFloat = 64
        // Toolbar search field: fits the placeholder 「搜索说话者或音色」.
        static let toolbarSearchWidth: CGFloat = 220
        // Existing window geometry, preserved during S5.5 (product layout, inferred).
        static let lineupWidth: CGFloat = 1180, lineupHeight: CGFloat = 740
        static let menuGlyph: CGFloat = 18, menuStatusGap: CGFloat = 3, menuCount: CGFloat = 12
        static let menuWidth: CGFloat = 300, sidebar: CGFloat = 170
        static let settingsWidth: CGFloat = 820, settingsHeight: CGFloat = 620
        static let readingWidth: CGFloat = 860
        static let onboardingWidth: CGFloat = 720, onboardingHeight: CGFloat = 620
        static let onboardingSourceLabel: CGFloat = 110
        static let fallbackConnectionHeight: CGFloat = 520
        static let connectionWidth: CGFloat = 530, connectionHeight: CGFloat = 420
        static let voiceWidth: CGFloat = 490, voiceHeight: CGFloat = 360, editorWidth: CGFloat = 580
        static let capsuleWidth: CGFloat = 520, capsuleHeight: CGFloat = 48, capsuleTop: CGFloat = 80
        static let stroke: CGFloat = 1, highlightedStroke: CGFloat = 1.5
    }
    enum Opacity {
        static let hover = 0.08, pressed = 0.14, selected = 0.15, disabled = 0.4, mutedRow = 0.6
        static let border = 0.12, contrastBorder = 0.5, visible = 1.0, hidden = 0.0
    }
    enum Duration {
        static let relativeTimeRefresh: TimeInterval = 1
    }
    enum Motion {
        static let fast = Animation.easeInOut(duration: 0.10)
        static let normal = Animation.easeInOut(duration: 0.15)
        static let slow = Animation.easeInOut(duration: 0.20)
        static let panel = Animation.easeInOut(duration: 0.30)
        static func or(_ animation: Animation, reduce: Bool) -> Animation? { reduce ? nil : animation }
        /// Playback status-dot loops (#130). Starting points adapted from open-claude-ui's
        /// StatusIndicators; tune against native previews, not treated as official values.
        static let breathePeriod: TimeInterval = 2.4, breatheFloor = 0.35
        static let dotsPeriod: TimeInterval = 1.9, dotsStagger: TimeInterval = 0.15, dotsLift: CGFloat = 2
        static let pulsePeriod: TimeInterval = 1.2, pulseReach: CGFloat = 1.6, pulseStartOpacity = 0.55
        /// Capsule entrance: stiffness 320, damping 28, mass 1.
        static let capsuleSpring = Animation.interpolatingSpring(mass: 1, stiffness: 320, damping: 28)
        static let capsuleEntryScale: CGFloat = 0.96
        /// Preset confirmation and sample text fade (工单 #264 定版: 160ms ease-out, cards press to 0.98).
        static let reveal = Animation.easeOut(duration: 0.16)
        static let pressedScale: CGFloat = 0.98
    }
    enum Surface {
        static let canvas = Color(nsColor: NSColor(name: nil) { appearance in
            appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
                ? NSColor(srgbRed: 0.11, green: 0.106, blue: 0.098, alpha: 1)
                : NSColor(srgbRed: 0.98, green: 0.973, blue: 0.96, alpha: 1)
        })
        static let card = Color(nsColor: NSColor(name: nil) { appearance in
            appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
                ? NSColor(srgbRed: 0.15, green: 0.141, blue: 0.13, alpha: 1)
                : NSColor(srgbRed: 0.953, green: 0.941, blue: 0.918, alpha: 1)
        })
        /// 传统中国色「秋香／缃色」：替代刺眼的亮橙色做温和提示，避免同页双强调色冲突。
        static let caution = Color(nsColor: NSColor(name: nil) { appearance in
            appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
                ? NSColor(srgbRed: 0.788, green: 0.659, blue: 0.416, alpha: 1)
                : NSColor(srgbRed: 0.549, green: 0.427, blue: 0.247, alpha: 1)
        })
    }
}

struct HitArea: ViewModifier {
    func body(content: Content) -> some View {
        content.frame(minWidth: Theme.Size.hitMin, minHeight: Theme.Size.hitMin).contentShape(Rectangle())
    }
}
extension View {
    func hitArea() -> some View { modifier(HitArea()) }
}

/// Native bordered controls retain their focus ring, with the minimum target inside the button.
struct RegularButtonStyle: PrimitiveButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        Button(action: configuration.trigger) { configuration.label.hitArea() }
            .buttonStyle(.bordered).controlSize(.regular)
    }
}

/// Includes system disclosure and inspector animations, not only custom hover feedback.
struct AccessibleMotion: ViewModifier {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    func body(content: Content) -> some View {
        content.transaction { transaction in
            if reduceMotion { transaction.animation = nil; transaction.disablesAnimations = true }
        }
    }
}
