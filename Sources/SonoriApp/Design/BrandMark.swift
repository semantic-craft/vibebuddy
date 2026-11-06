import AppKit
import SwiftUI

/// Brand marks as 24×24 SVG path data, drawn white on a brand-coloured rounded
/// tile, following VibeBuddy's AgentBrand approach. Sources: simple-icons (CC0)
/// for OpenAI, Cursor, Gemini, MiniMax, ByteDance (Doubao), DeepSeek, Qwen,
/// Microsoft Edge and Apple; VibeBuddy's reductions (MIT, same author) for
/// Grok, Grok Bot and Antigravity.
///
/// Cindy's mark is a bundled bitmap instead of a path: its official icon is an
/// illustration (red field, girl and black cat), so it cannot be reduced to a single
/// path the way the flat logos above can. The images in `Resources/cindy-mark-*.png`
/// were exported from the Cindy app icon installed on this Mac
/// (`/Applications/Cindy.app/Contents/Resources/electron.icns`, 1024×1024), cropped to
/// the artwork's opaque bounds, then scaled to the two tile sizes Sonori draws (28pt and
/// 20pt) at 1× and 2×. It is Cindy's own artwork; no further licence is claimed here.
struct BrandMark: Equatable {
    let path: String?
    let symbol: String
    let tint: Color
    /// Bundled raster mark for artwork that cannot be reduced to one path; nil keeps the
    /// path/symbol form. `BrandTile` resolves it through `MarkImage`.
    var image: String? = nil

    static func platform(_ source: String) -> BrandMark {
        switch source {
        case "cindy": return .init(path: nil, symbol: "sparkles", tint: .brand(0xF70121), image: "cindy-mark")
        case "claude-code": return .init(path: nil, symbol: "asterisk", tint: .brand(0x6E5544))
        case "deepseek-harness": return .init(path: Paths.deepseek, symbol: "terminal", tint: .brand(0x3B5384))
        case "codex": return .init(path: Paths.openai, symbol: "terminal", tint: .brand(0x23211E))
        case "grok-build": return .init(path: Paths.grok, symbol: "terminal", tint: .brand(0x23211E))
        case "zcode": return .init(path: Paths.zcode, symbol: "terminal", tint: .brand(0x33302C))
        case "antigravity": return .init(path: nil, symbol: "sparkles", tint: .brand(0x3B5B7C))
        case "grok-bot": return .init(path: Paths.grokBot, symbol: "bubble.left.and.bubble.right", tint: .brand(0x397B84))
        case "herdr": return .init(path: nil, symbol: "rectangle.split.3x1", tint: .brand(0x2E7D6B))
        default: return .init(path: nil, symbol: "app.dashed", tint: .brand(0x6E6A63))
        }
    }

    static func provider(_ id: String) -> BrandMark {
        switch id {
        case "grok": return .init(path: Paths.grok, symbol: "waveform", tint: .brand(0x23211E))
        case "gemini": return .init(path: Paths.gemini, symbol: "waveform", tint: .brand(0x6E5B8A))
        case "openai": return .init(path: Paths.openai, symbol: "waveform", tint: .brand(0x1E7A65))
        case "qwen": return .init(path: Paths.qwen, symbol: "waveform", tint: .brand(0x524DA3))
        case "doubao": return .init(path: Paths.bytedance, symbol: "waveform", tint: .brand(0x3D6E85))
        case "minimax": return .init(path: Paths.minimax, symbol: "waveform", tint: .brand(0xA83E53))
        case "deepseek": return .init(path: Paths.deepseek, symbol: "waveform", tint: .brand(0x3B5384))
        case "edgeTTS": return .init(path: Paths.edge, symbol: "waveform", tint: .brand(0x2E7D6B))
        default: return .init(path: Paths.apple, symbol: "apple.logo", tint: .brand(0x6E6A63))
        }
    }

    enum Paths {
        // Z.ai Z mark, scaled from upstream logo-zai.svg (Apache-2.0, zai-org/ZCode); the tile
        // colour is the mark's own square background.
        static let zcode = "M4.48 5.30H12.40L11.29 6.88C11.12 7.12 10.83 7.27 10.52 7.27H4.48ZM19.91 5.30L10.42 18.75H4.09L13.58 5.30ZM11.61 18.75L12.73 17.17C12.90 16.92 13.19 16.77 13.50 16.77H19.52V18.75Z"
        static let grokBot = "M1 9C5 4.5 10 3 14.5 5C20 7.5 23 14 23 19.5C23 22 21.5 23 19 23H5C2.5 23 1 21.5 1 19V9zM9.5 11C8.5 11.6 8.3 12.6 8.9 13.6L11 17C11.6 18 12.7 18.3 13.7 17.7C14.7 17.1 14.9 16 14.3 15L12.2 11.6C11.6 10.6 10.5 10.4 9.5 11zM15.3 8.2C14.5 8.7 14.5 9.6 15.1 10.5L17.3 14C17.9 14.9 18.8 15.2 19.5 14.7C20.2 14.2 20.1 13.3 19.6 12.4L17.4 8.9C16.8 8 16 7.7 15.3 8.2z"
        static let grok = "M12 2.5a9.5 9.5 0 1 1 0 19a9.5 9.5 0 1 1 0-19zM12 5.5a6.5 6.5 0 1 0 0 13a6.5 6.5 0 1 0 0-13zM4.13 22.13 1.87 19.87 19.87 1.87l2.26 2.26z"
        static let openai = "M22.2819 9.8211a5.9847 5.9847 0 0 0-.5157-4.9108 6.0462 6.0462 0 0 0-6.5098-2.9A6.0651 6.0651 0 0 0 4.9807 4.1818a5.9847 5.9847 0 0 0-3.9977 2.9 6.0462 6.0462 0 0 0 .7427 7.0966 5.98 5.98 0 0 0 .511 4.9107 6.051 6.051 0 0 0 6.5146 2.9001A5.9847 5.9847 0 0 0 13.2599 24a6.0557 6.0557 0 0 0 5.7718-4.2058 5.9894 5.9894 0 0 0 3.9977-2.9001 6.0557 6.0557 0 0 0-.7475-7.0729zm-9.022 12.6081a4.4755 4.4755 0 0 1-2.8764-1.0408l.1419-.0804 4.7783-2.7582a.7948.7948 0 0 0 .3927-.6813v-6.7369l2.02 1.1686a.071.071 0 0 1 .038.052v5.5826a4.504 4.504 0 0 1-4.4945 4.4944zm-9.6607-4.1254a4.4708 4.4708 0 0 1-.5346-3.0137l.142.0852 4.783 2.7582a.7712.7712 0 0 0 .7806 0l5.8428-3.3685v2.3324a.0804.0804 0 0 1-.0332.0615L9.74 19.9502a4.4992 4.4992 0 0 1-6.1408-1.6464zM2.3408 7.8956a4.485 4.485 0 0 1 2.3655-1.9728V11.6a.7664.7664 0 0 0 .3879.6765l5.8144 3.3543-2.0201 1.1685a.0757.0757 0 0 1-.071 0l-4.8303-2.7865A4.504 4.504 0 0 1 2.3408 7.872zm16.5963 3.8558L13.1038 8.364 15.1192 7.2a.0757.0757 0 0 1 .071 0l4.8303 2.7913a4.4944 4.4944 0 0 1-.6765 8.1042v-5.6772a.79.79 0 0 0-.407-.667zm2.0107-3.0231l-.142-.0852-4.7735-2.7818a.7759.7759 0 0 0-.7854 0L9.409 9.2297V6.8974a.0662.0662 0 0 1 .0284-.0615l4.8303-2.7866a4.4992 4.4992 0 0 1 6.6802 4.66zM8.3065 12.863l-2.02-1.1638a.0804.0804 0 0 1-.038-.0567V6.0742a4.4992 4.4992 0 0 1 7.3757-3.4537l-.142.0805L8.704 5.459a.7948.7948 0 0 0-.3927.6813zm1.0976-2.3654l2.602-1.4998 2.6069 1.4998v2.9994l-2.5974 1.4997-2.6067-1.4997Z"
        static let gemini = "M11.04 19.32Q12 21.51 12 24q0-2.49.93-4.68.96-2.19 2.58-3.81t3.81-2.55Q21.51 12 24 12q-2.49 0-4.68-.93a12.3 12.3 0 0 1-3.81-2.58 12.3 12.3 0 0 1-2.58-3.81Q12 2.49 12 0q0 2.49-.96 4.68-.93 2.19-2.55 3.81a12.3 12.3 0 0 1-3.81 2.58Q2.49 12 0 12q2.49 0 4.68.96 2.19.93 3.81 2.55t2.55 3.81"
        static let minimax = "M11.43 3.92a.86.86 0 1 0-1.718 0v14.236a1.999 1.999 0 0 1-3.997 0V9.022a.86.86 0 1 0-1.718 0v3.87a1.999 1.999 0 0 1-3.997 0V11.49a.57.57 0 0 1 1.139 0v1.404a.86.86 0 0 0 1.719 0V9.022a1.999 1.999 0 0 1 3.997 0v9.134a.86.86 0 0 0 1.719 0V3.92a1.998 1.998 0 1 1 3.996 0v11.788a.57.57 0 1 1-1.139 0zm10.572 3.105a2 2 0 0 0-1.999 1.997v7.63a.86.86 0 0 1-1.718 0V3.923a1.999 1.999 0 0 0-3.997 0v16.16a.86.86 0 0 1-1.719 0V18.08a.57.57 0 1 0-1.138 0v2a1.998 1.998 0 0 0 3.996 0V3.92a.86.86 0 0 1 1.719 0v12.73a1.999 1.999 0 0 0 3.996 0V9.023a.86.86 0 1 1 1.72 0v6.686a.57.57 0 0 0 1.138 0V9.022a2 2 0 0 0-1.998-1.997"
        static let bytedance = "M19.8772 1.4685L24 2.5326v18.9426l-4.1228 1.0563V1.4685zm-13.3481 9.428l4.115 1.0641v8.9786l-4.115 1.0642v-11.107zM0 2.572l4.115 1.0642v16.7354L0 21.428V2.572zm17.4553 5.6205v11.107l-4.1228-1.0642V9.2568l4.1228-1.0642z"
        static let deepseek = "M23.748 4.651c-.254-.124-.364.113-.512.233-.051.04-.094.09-.137.137-.372.397-.806.657-1.373.626-.829-.046-1.537.214-2.163.848-.133-.782-.575-1.248-1.247-1.548-.352-.155-.708-.311-.955-.65-.172-.24-.219-.509-.305-.774-.055-.16-.11-.323-.293-.35-.2-.031-.278.136-.356.276-.313.572-.434 1.202-.422 1.84.027 1.436.633 2.58 1.838 3.393.137.094.172.187.129.323-.082.28-.18.553-.266.833-.055.179-.137.218-.328.14a5.5 5.5 0 0 1-1.737-1.179c-.857-.828-1.631-1.743-2.597-2.46a12 12 0 0 0-.689-.47c-.985-.957.13-1.743.387-1.836.27-.098.094-.433-.778-.428-.872.003-1.67.295-2.687.685a3 3 0 0 1-.465.136 9.6 9.6 0 0 0-2.883-.101c-1.885.21-3.39 1.1-4.497 2.622C.082 8.776-.231 10.854.152 13.02c.403 2.284 1.568 4.175 3.36 5.653 1.857 1.533 3.997 2.284 6.438 2.14 1.482-.085 3.132-.284 4.994-1.86.47.234.962.328 1.78.398.629.058 1.235-.031 1.705-.129.735-.155.684-.836.418-.961-2.155-1.004-1.682-.595-2.112-.926 1.095-1.295 2.768-3.598 3.284-6.733.05-.346.115-.834.108-1.114-.004-.171.035-.238.23-.257a4.2 4.2 0 0 0 1.545-.475c1.397-.763 1.96-2.016 2.093-3.517.02-.23-.004-.467-.247-.588M11.58 18.168c-2.088-1.642-3.101-2.183-3.52-2.16-.39.024-.32.472-.234.763.09.288.207.487.371.74.114.167.192.416-.113.603-.673.416-1.842-.14-1.897-.168-1.361-.801-2.5-1.86-3.301-3.306-.775-1.393-1.225-2.888-1.299-4.482-.02-.385.094-.522.477-.592a4.7 4.7 0 0 1 1.53-.038c2.131.311 3.946 1.264 5.467 2.774.868.86 1.525 1.887 2.202 2.89.72 1.066 1.494 2.082 2.48 2.915.348.291.626.513.892.677-.802.09-2.14.109-3.055-.615zm1.001-6.44a.306.306 0 0 1 .415-.287.3.3 0 0 1 .113.074.3.3 0 0 1 .086.214c0 .17-.136.307-.308.307a.303.303 0 0 1-.306-.307m3.11 1.596c-.2.081-.4.151-.591.16a1.25 1.25 0 0 1-.798-.254c-.274-.23-.47-.358-.551-.758a1.7 1.7 0 0 1 .015-.588c.07-.327-.007-.537-.238-.727-.188-.156-.426-.199-.689-.199a.6.6 0 0 1-.254-.078.253.253 0 0 1-.114-.358 1 1 0 0 1 .192-.21c.356-.202.767-.136 1.146.016.352.144.618.408 1.001.782.392.451.462.576.685.915.176.264.336.536.446.848.066.194-.02.353-.25.45"
        static let qwen = "M23.919 14.545 20.817 9.17l1.47-2.544a.56.56 0 0 0 0-.566l-1.633-2.83a.57.57 0 0 0-.49-.283h-6.207L12.487.402a.57.57 0 0 0-.49-.284H8.732a.56.56 0 0 0-.49.284L5.139 5.775h-2.94a.56.56 0 0 0-.49.284L.077 8.887a.56.56 0 0 0 0 .567L3.18 14.83l-1.47 2.545a.56.56 0 0 0 0 .566l1.634 2.83a.57.57 0 0 0 .49.283h6.205l1.47 2.545a.57.57 0 0 0 .49.284h3.266a.57.57 0 0 0 .49-.284l3.104-5.375h2.94a.57.57 0 0 0 .49-.283l1.634-2.828a.55.55 0 0 0-.004-.568M8.733.686l1.634 2.828-1.634 2.828H21.8L20.164 9.17H7.425L5.63 6.06Zm1.306 19.801-6.205-.002 1.634-2.83h3.265L2.201 6.344h3.267q3.182 5.517 6.367 11.032zm10.124-5.66L18.53 12l-6.532 11.315-1.634-2.83c2.129-3.673 4.25-7.351 6.373-11.028h3.592l3.102 5.374z"
        static let edge = "M21.86 17.86q.14 0 .25.12.1.13.1.25t-.11.33l-.32.46-.43.53-.44.5q-.21.25-.38.42l-.22.23q-.58.53-1.34 1.04-.76.51-1.6.91-.86.4-1.74.64t-1.67.24q-.9 0-1.69-.28-.8-.28-1.48-.78-.68-.5-1.22-1.17-.53-.66-.92-1.44-.38-.77-.58-1.6-.2-.83-.2-1.67 0-1 .32-1.96.33-.97.87-1.8.14.95.55 1.77.41.82 1.02 1.5.6.68 1.38 1.21.78.54 1.64.9.86.36 1.77.56.92.2 1.8.2 1.12 0 2.18-.24 1.06-.23 2.06-.72l.2-.1.2-.05zm-15.5-1.27q0 1.1.27 2.15.27 1.06.78 2.03.51.96 1.24 1.77.74.82 1.66 1.4-1.47-.2-2.8-.74-1.33-.55-2.48-1.37-1.15-.83-2.08-1.9-.92-1.07-1.58-2.33T.36 14.94Q0 13.54 0 12.06q0-.81.32-1.49.31-.68.83-1.23.53-.55 1.2-.96.66-.4 1.35-.66.74-.27 1.5-.39.78-.12 1.55-.12.7 0 1.42.1.72.12 1.4.35.68.23 1.32.57.63.35 1.16.83-.35 0-.7.07-.33.07-.65.23v-.02q-.63.28-1.2.74-.57.46-1.05 1.04-.48.58-.87 1.26-.38.67-.65 1.39-.27.71-.42 1.44-.15.72-.15 1.38zM11.96.06q1.7 0 3.33.39 1.63.38 3.07 1.15 1.43.77 2.62 1.93 1.18 1.16 1.98 2.7.49.94.76 1.96.28 1 .28 2.08 0 .89-.23 1.7-.24.8-.69 1.48-.45.68-1.1 1.22-.64.53-1.45.88-.54.24-1.11.36-.58.13-1.16.13-.42 0-.97-.03-.54-.03-1.1-.12-.55-.1-1.05-.28-.5-.19-.84-.5-.12-.09-.23-.24-.1-.16-.1-.33 0-.15.16-.35.16-.2.35-.5.2-.28.36-.68.16-.4.16-.95 0-1.06-.4-1.96-.4-.91-1.06-1.64-.66-.74-1.52-1.28-.86-.55-1.79-.89-.84-.3-1.72-.44-.87-.14-1.76-.14-1.55 0-3.06.45T.94 7.55q.71-1.74 1.81-3.13 1.1-1.38 2.52-2.35Q6.68 1.1 8.37.58q1.7-.52 3.58-.52Z"
        static let apple = "M12.152 6.896c-.948 0-2.415-1.078-3.96-1.04-2.04.027-3.91 1.183-4.961 3.014-2.117 3.675-.546 9.103 1.519 12.09 1.013 1.454 2.208 3.09 3.792 3.039 1.52-.065 2.09-.987 3.935-.987 1.831 0 2.35.987 3.96.948 1.637-.026 2.676-1.48 3.676-2.948 1.156-1.688 1.636-3.325 1.662-3.415-.039-.013-3.182-1.221-3.22-4.857-.026-3.04 2.48-4.494 2.597-4.559-1.429-2.09-3.623-2.324-4.39-2.376-2-.156-3.675 1.09-4.61 1.09zM15.53 3.83c.843-1.012 1.4-2.427 1.245-3.83-1.207.052-2.662.805-3.532 1.818-.78.896-1.454 2.338-1.273 3.714 1.338.104 2.715-.688 3.559-1.701"
    }
}

extension Color {
    /// sRGB brand hue from a 0xRRGGBB literal.
    static func brand(_ hex: UInt32) -> Color {
        Color(.sRGB, red: Double((hex >> 16) & 0xFF) / 255, green: Double((hex >> 8) & 0xFF) / 255, blue: Double(hex & 0xFF) / 255)
    }
}

/// A brand mark in a continuous rounded tile; the tile keeps a fixed column width.
struct BrandTile: View {
    let mark: BrandMark
    var size: CGFloat = Theme.Size.tile
    private var tile: RoundedRectangle { RoundedRectangle(cornerRadius: size * Theme.Radius.tileRatio, style: .continuous) }
    var body: some View {
        ZStack {
            tile.fill(mark.tint)
            // A bitmap mark fills the tile edge to edge like an app icon; the tile's own
            // continuous corners do the clipping. A missing image falls back to the symbol.
            if let image = mark.image, let raster = MarkImage.load(image, size: size) {
                Image(nsImage: raster).resizable().interpolation(.high)
            } else if let path = mark.path {
                SVGPathShape(path).fill(.white).frame(width: size * Theme.Size.markRatio, height: size * Theme.Size.markRatio)
            } else {
                Image(systemName: mark.symbol).font(Theme.Font.tileSymbol).foregroundStyle(.white)
            }
        }
        .frame(width: size, height: size)
        .clipShape(tile)
        .accessibilityHidden(true)
    }
}

/// Raster brand marks bundled in `Resources`. Each is prepared at the size its tile draws
/// (`<base>-<pt>.png`) plus a 2× companion (`<base>-<pt>@2x.png`), so both Retina and 1×
/// windows draw a natively sized bitmap instead of scaling one large render.
enum MarkImage {
    /// Decoded marks by tier; the tiles redraw on every list update and a decode per draw
    /// would be wasted work. `NSCache` is thread-safe, and tiles are only built on the main actor.
    private nonisolated(unsafe) static let cache = NSCache<NSString, NSImage>()

    static func url(_ base: String, size: CGFloat, scale: Int = 1) -> URL? {
        let name = "\(base)-\(Int(size.rounded()))" + (scale > 1 ? "@\(scale)x" : "")
        return Bundle.module.url(forResource: name, withExtension: "png", subdirectory: "Resources")
    }

    static func load(_ base: String, size: CGFloat) -> NSImage? {
        let key = "\(base)-\(Int(size.rounded()))" as NSString
        if let cached = cache.object(forKey: key) { return cached }
        let logical = NSSize(width: size, height: size)
        let image = NSImage(size: logical)
        for scale in [1, 2] {
            guard let source = url(base, size: size, scale: scale),
                  let data = try? Data(contentsOf: source),
                  let representation = NSBitmapImageRep(data: data) else { continue }
            representation.size = logical
            image.addRepresentation(representation)
        }
        guard !image.representations.isEmpty else { return nil }
        cache.setObject(image, forKey: key)
        return image
    }
}
