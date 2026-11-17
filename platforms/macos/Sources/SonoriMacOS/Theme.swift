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
        public static let menuPanelPreview = CGSize(width: 300, height: 420)
    }

    private static func hexNibble(_ byte: UInt8) -> UInt32? {
        switch byte {
        case 0x30...0x39: return UInt32(byte - 0x30)
        case 0x41...0x46: return UInt32(byte - 0x41 + 10)
        case 0x61...0x66: return UInt32(byte - 0x61 + 10)
        default: return nil
        }
    }

    public static func color(hex: String) -> Color {
        var value: UInt32 = 0
        var digitCount = 0
        var started = false
        var trailingSpace = false

        for byte in hex.utf8 {
            if byte == 0x20 || byte == 0x09 || byte == 0x0A || byte == 0x0D {
                if started { trailingSpace = true }
                continue
            }
            if !started && byte == 0x23 {
                started = true
                continue
            }
            if trailingSpace {
                return Color(.sRGB, red: 0.43, green: 0.42, blue: 0.39, opacity: 1)
            }
            started = true
            guard let nibble = hexNibble(byte) else {
                return Color(.sRGB, red: 0.43, green: 0.42, blue: 0.39, opacity: 1)
            }
            digitCount += 1
            if digitCount > 6 {
                return Color(.sRGB, red: 0.43, green: 0.42, blue: 0.39, opacity: 1)
            }
            value = (value << 4) | nibble
        }

        if digitCount == 6 {
            let r = Double((value >> 16) & 0xFF) / 255.0
            let g = Double((value >> 8) & 0xFF) / 255.0
            let b = Double(value & 0xFF) / 255.0
            return Color(.sRGB, red: r, green: g, blue: b, opacity: 1)
        }
        return Color(.sRGB, red: 0.43, green: 0.42, blue: 0.39, opacity: 1)
    }
}

private enum BrandAppArtwork {
    static let images: [String: NSImage] = {
        var result: [String: NSImage] = [:]
        for name in ["deepseek-harness", "antigravity", "grok-bot", "herdr"] {
            if let url = Bundle.module.url(forResource: name, withExtension: "icns"),
               let image = NSImage(contentsOf: url) {
                result[name] = image
            }
        }
        return result
    }()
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

    var artwork: NSImage? {
        guard spec.iconKind == "appIcon" else { return nil }
        return BrandAppArtwork.images[spec.iconToken]
    }

    var brandPath: String? {
        guard spec.iconKind == "svgPath" else { return nil }
        switch spec.iconToken {
        case "Paths.openai": return BrandPaths.openai
        case "Paths.deepseek": return BrandPaths.deepseek
        case "Paths.grok": return BrandPaths.grok
        case "Paths.grokBot": return BrandPaths.grokBot
        case "Paths.minimax": return BrandPaths.minimax
        case "Paths.gemini": return BrandPaths.gemini
        case "Paths.qwen": return BrandPaths.qwen
        case "Paths.bytedance": return BrandPaths.bytedance
        case "Paths.edge": return BrandPaths.edge
        case "Paths.apple": return BrandPaths.apple
        default: return nil
        }
    }

    public var body: some View {
        ZStack {
            if let artwork {
                Image(nsImage: artwork).resizable().interpolation(.high)
            } else {
                RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                    .fill(CalmNativeTheme.color(hex: spec.hexColor))
                if let brandPath {
                    SVGPathShape(brandPath).fill(.white)
                        .frame(width: size * 0.68, height: size * 0.68)
                } else {
                    Image(systemName: spec.iconKind == "sfSymbol" ? spec.iconToken : "app.dashed")
                        .font(.system(size: size * 0.48, weight: .semibold))
                        .foregroundStyle(Color.white)
                }
            }
        }
        .frame(width: size, height: size)
        .clipShape(RoundedRectangle(cornerRadius: cornerRadius, style: .continuous))
        .accessibilityLabel(spec.label)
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

public struct BridgeErrorBanner: View {
    public let message: String
    public let onDismiss: () -> Void
    @Environment(\.colorScheme) private var colorScheme

    public init(message: String, onDismiss: @escaping () -> Void) {
        self.message = message
        self.onDismiss = onDismiss
    }

    public var body: some View {
        HStack(spacing: 8) {
            Image(systemName: "exclamationmark.triangle.fill")
                .foregroundStyle(.red)
                .accessibilityHidden(true)
            Text(message)
                .font(.system(size: 12))
                .foregroundStyle(.red)
                .lineLimit(2)
            Spacer()
            Button("关闭", action: onDismiss)
                .controlSize(.small)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 8)
        .background(CalmNativeTheme.Surface.card(colorScheme))
    }
}
