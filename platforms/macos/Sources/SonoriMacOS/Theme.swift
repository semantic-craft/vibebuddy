import AppKit

public enum CalmNativeTheme {
    public enum Surface {
        public static let canvas = NSColor(name: nil) { appearance in
            appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
                ? NSColor(srgbRed: 0.110, green: 0.106, blue: 0.098, alpha: 1)
                : NSColor(srgbRed: 0.980, green: 0.973, blue: 0.960, alpha: 1)
        }
        public static let card = NSColor(name: nil) { appearance in
            appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
                ? NSColor(srgbRed: 0.150, green: 0.141, blue: 0.130, alpha: 1)
                : NSColor(srgbRed: 0.953, green: 0.941, blue: 0.918, alpha: 1)
        }
        public static let caution = NSColor(name: nil) { appearance in
            appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
                ? NSColor(srgbRed: 0.788, green: 0.659, blue: 0.416, alpha: 1)
                : NSColor(srgbRed: 0.549, green: 0.427, blue: 0.247, alpha: 1)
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
        public static let onboardingSourceLabelWidth: CGFloat = 140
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

    public static func color(hex: String) -> NSColor {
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
                return NSColor(srgbRed: 0.43, green: 0.42, blue: 0.39, alpha: 1)
            }
            started = true
            guard let nibble = hexNibble(byte) else {
                return NSColor(srgbRed: 0.43, green: 0.42, blue: 0.39, alpha: 1)
            }
            digitCount += 1
            if digitCount > 6 {
                return NSColor(srgbRed: 0.43, green: 0.42, blue: 0.39, alpha: 1)
            }
            value = (value << 4) | nibble
        }

        if digitCount == 6 {
            let r = Double((value >> 16) & 0xFF) / 255.0
            let g = Double((value >> 8) & 0xFF) / 255.0
            let b = Double(value & 0xFF) / 255.0
            return NSColor(srgbRed: r, green: g, blue: b, alpha: 1)
        }
        return NSColor(srgbRed: 0.43, green: 0.42, blue: 0.39, alpha: 1)
    }
}

@MainActor
private enum BrandAppArtwork {
    static let images: [String: NSImage] = {
        var result: [String: NSImage] = [:]
        for name in ["deepseek-harness", "antigravity", "herdr"] {
            if let url = Bundle.module.url(forResource: name, withExtension: "icns"),
               let image = NSImage(contentsOf: url) {
                result[name] = image
            }
        }
        return result
    }()
}

public final class BrandTileView: NSView {
    public private(set) var spec: BrandTileSpec
    public let size: CGFloat

    public init(spec: BrandTileSpec, size: CGFloat = 20) {
        self.spec = spec
        self.size = size
        super.init(frame: NSRect(x: 0, y: 0, width: size, height: size))
        setAccessibilityElement(true)
        setAccessibilityRole(.image)
        update(spec)
        sized(width: size, height: size)
    }

    func update(_ spec: BrandTileSpec) {
        self.spec = spec
        setAccessibilityLabel(spec.label)
        setAccessibilityIdentifier("brandTile.\(spec.id)")
        needsDisplay = true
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
        case "Paths.minimax": return BrandPaths.minimax
        case "Paths.gemini": return BrandPaths.gemini
        case "Paths.qwen": return BrandPaths.qwen
        case "Paths.bytedance": return BrandPaths.bytedance
        case "Paths.edge": return BrandPaths.edge
        case "Paths.apple": return BrandPaths.apple
        default: return nil
        }
    }

    @available(*, unavailable)
    required public init?(coder: NSCoder) { fatalError() }

    public override var isFlipped: Bool { true }
    public override var intrinsicContentSize: NSSize { NSSize(width: size, height: size) }

    public override func draw(_ dirtyRect: NSRect) {
        let tile = NSBezierPath(roundedRect: bounds, xRadius: cornerRadius, yRadius: cornerRadius)
        tile.addClip()
        NSGraphicsContext.current?.imageInterpolation = .high
        if let artwork {
            artwork.draw(in: bounds, from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
            return
        }
        CalmNativeTheme.color(hex: spec.hexColor).setFill()
        tile.fill()
        let inner = bounds.insetBy(dx: size * 0.16, dy: size * 0.16)
        NSColor.white.setFill()
        if let brandPath {
            NSBezierPath(cgPath: SVGPathShape(brandPath).path(in: inner)).fill()
        } else {
            let name = spec.iconKind == "sfSymbol" ? spec.iconToken : "app.dashed"
            let image = NSImage(systemSymbolName: name, accessibilityDescription: nil)?
                .withSymbolConfiguration(.init(paletteColors: [.white]))
            image?.draw(in: inner, from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
        }
    }
}

@MainActor
func sourceBadge(_ text: String, overridden: Bool = false) -> NSView {
    let badge = SourceBadgeView()
    badge.update(text, overridden: overridden)
    return badge
}

final class SourceBadgeView: SurfaceStack {
    private let title = label("", 11, .medium)

    init() {
        super.init(inset: 3)
        setContent([title])
    }

    func update(_ text: String, overridden: Bool) {
        let color = overridden ? CalmNativeTheme.Surface.caution : NSColor.secondaryLabelColor
        title.stringValue = text
        title.textColor = color
        decorate(color.withAlphaComponent(0.12), radius: 8)
    }
}

@MainActor
func errorBanner(_ message: String?, bridge: SonoriBridge) -> NSView? {
    guard let message else { return nil }
    return card([row([
        symbol("exclamationmark.triangle.fill", color: .systemRed),
        label(message, color: .systemRed, lines: 2),
        button("关闭") { bridge.clearError() }
    ])])
}
