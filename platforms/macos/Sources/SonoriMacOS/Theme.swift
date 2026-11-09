import SwiftUI

public enum CalmNativeTheme {
    public enum Surface {
        public static func canvas(_ scheme: ColorScheme) -> Color {
            scheme == .dark
                ? Color(.sRGB, red: 0.110, green: 0.106, blue: 0.098, opacity: 1)
                : Color(.sRGB, red: 0.980, green: 0.973, blue: 0.960, opacity: 1)
        }
        public static func card(_ scheme: ColorScheme) -> Color {
            scheme == .dark
                ? Color(.sRGB, red: 0.150, green: 0.141, blue: 0.130, opacity: 1)
                : Color(.sRGB, red: 0.953, green: 0.941, blue: 0.918, opacity: 1)
        }
        public static func caution(_ scheme: ColorScheme) -> Color {
            scheme == .dark
                ? Color(.sRGB, red: 0.788, green: 0.659, blue: 0.416, opacity: 1)
                : Color(.sRGB, red: 0.549, green: 0.427, blue: 0.247, opacity: 1)
        }
    }

    public enum Opacity {
        public static let hover: Double = 0.08
        public static let pressed: Double = 0.14
        public static let selected: Double = 0.15
        public static let disabled: Double = 0.40
        public static let mutedRow: Double = 0.60
        public static let border: Double = 0.12
    }

    public enum Space {
        public static let xxs: CGFloat = 2
        public static let xs: CGFloat = 4
        public static let sm: CGFloat = 8
        public static let md: CGFloat = 12
        public static let lg: CGFloat = 16
        public static let xl: CGFloat = 20
        public static let xxl: CGFloat = 24
    }

    public enum Radius {
        public static let sm: CGFloat = 4
        public static let base: CGFloat = 6
        public static let lg: CGFloat = 8
        public static let xl: CGFloat = 12
        public static let tileRatio: CGFloat = 0.25
    }

    public enum Size {
        public static let lineupWindow = CGSize(width: 1180, height: 740)
        public static let lineupSidebarWidth: CGFloat = 280
        public static let lineupSidebarRowHeight: CGFloat = 52
        public static let lineupCenterMinWidth: CGFloat = 360
        public static let lineupFilterWidth: CGFloat = 200
        public static let toolbarSearchWidth: CGFloat = 220
        public static let lineupTimeColumnWidth: CGFloat = 64
        public static let voiceDrawerWidth: CGFloat = 380
        public static let settingsWindow = CGSize(width: 820, height: 620)
        public static let settingsSidebarWidth: CGFloat = 170
        public static let onboardingWindow = CGSize(width: 720, height: 620)
        public static let onboardingSourceLabelWidth: CGFloat = 110
    }

    public static func color(hex: String) -> Color {
        let clean = hex.trimmingCharacters(in: CharacterSet.alphanumerics.inverted)
        var int: UInt64 = 0
        Scanner(string: clean).scanHexInt64(&int)
        if clean.count == 6 {
            let r = Double((int >> 16) & 0xFF) / 255.0
            let g = Double((int >> 8) & 0xFF) / 255.0
            let b = Double(int & 0xFF) / 255.0
            return Color(.sRGB, red: r, green: g, blue: b, opacity: 1)
        }
        return Color(.sRGB, red: 0.43, green: 0.42, blue: 0.39, opacity: 1)
    }

    public static func brandSpec(forPlatform platformId: String) -> BrandTileSpec {
        switch platformId {
        case "cindy":
            return BrandTileSpec(id: "cindy", label: "Cindy", hexColor: "#F70121", iconKind: "bitmap", iconToken: "cindy-mark")
        case "claude-code":
            return BrandTileSpec(id: "claude-code", label: "Claude Code", hexColor: "#6E5544", iconKind: "sfSymbol", iconToken: "asterisk")
        case "deepseek-harness":
            return BrandTileSpec(id: "deepseek-harness", label: "DeepSeek Harness", hexColor: "#3B5384", iconKind: "svgPath", iconToken: "Paths.deepseek")
        case "codex":
            return BrandTileSpec(id: "codex", label: "Codex", hexColor: "#23211E", iconKind: "svgPath", iconToken: "Paths.openai")
        case "grok-build":
            return BrandTileSpec(id: "grok-build", label: "Grok Build", hexColor: "#23211E", iconKind: "svgPath", iconToken: "Paths.grok")
        case "zcode":
            return BrandTileSpec(id: "zcode", label: "ZCode", hexColor: "#33302C", iconKind: "svgPath", iconToken: "Paths.zcode")
        case "antigravity":
            return BrandTileSpec(id: "antigravity", label: "Antigravity", hexColor: "#3B5B7C", iconKind: "sfSymbol", iconToken: "sparkles")
        case "grok-bot":
            return BrandTileSpec(id: "grok-bot", label: "Grok Bot", hexColor: "#397B84", iconKind: "svgPath", iconToken: "Paths.grokBot")
        case "herdr":
            return BrandTileSpec(id: "herdr", label: "Herdr", hexColor: "#2E7D6B", iconKind: "sfSymbol", iconToken: "rectangle.split.3x1")
        default:
            return BrandTileSpec(id: platformId, label: platformId, hexColor: "#6E6A63", iconKind: "svgPath", iconToken: "Paths.apple")
        }
    }
}

public struct BrandTileView: View {
    public let spec: BrandTileSpec
    public let size: CGFloat

    public init(spec: BrandTileSpec, size: CGFloat = 20) {
        self.spec = spec
        self.size = size
    }

    public var cornerRadius: CGFloat {
        size * CalmNativeTheme.Radius.tileRatio
    }

    public var resolvedSymbolName: String {
        switch spec.iconToken {
        case "asterisk": return "asterisk"
        case "sparkles": return "sparkles"
        case "rectangle.split.3x1": return "rectangle.split.3x1"
        case "cindy-mark", "cindy": return "heart.fill"
        case "Paths.openai", "openai": return "cpu"
        case "Paths.deepseek", "deepseek": return "waveform.path.ecg"
        case "Paths.grok", "grok": return "bolt.fill"
        case "Paths.grokBot", "grok-bot": return "antenna.radiowaves.left.and.right"
        case "Paths.zcode", "zcode": return "chevron.left.forwardslash.chevron.right"
        case "Paths.minimax", "minimax": return "waveform"
        case "Paths.gemini", "gemini": return "sparkle"
        case "Paths.qwen", "qwen": return "cloud.fill"
        case "Paths.bytedance", "doubao": return "music.note"
        case "Paths.edge", "edge": return "globe"
        case "Paths.apple", "apple": return "apple.logo"
        default: return "speaker.wave.2.fill"
        }
    }

    public var body: some View {
        ZStack {
            RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                .fill(CalmNativeTheme.color(hex: spec.hexColor))
            Image(systemName: resolvedSymbolName)
                .font(.system(size: size * 0.48, weight: .semibold))
                .foregroundStyle(Color.white)
        }
        .frame(width: size, height: size)
        .accessibilityIdentifier("brandTile.\(spec.id)")
    }
}

public struct SourceBadgeView: View {
    public let text: String
    public let isOverridden: Bool
    @Environment(\.colorScheme) private var colorScheme

    public init(text: String, isOverridden: Bool = false) {
        self.text = text
        self.isOverridden = isOverridden
    }

    public var body: some View {
        Text(text)
            .font(.system(size: 10, weight: isOverridden ? .semibold : .regular))
            .foregroundStyle(isOverridden ? CalmNativeTheme.Surface.caution(colorScheme) : Color.secondary)
            .padding(.horizontal, 6)
            .padding(.vertical, 2)
            .background(
                Capsule()
                    .fill(
                        isOverridden
                            ? CalmNativeTheme.Surface.caution(colorScheme).opacity(0.16)
                            : Color.primary.opacity(0.06)
                    )
            )
    }
}
