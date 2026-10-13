import AppKit

/// Calm head geometry adapted from VibeBuddy's MIT BuddyCat. One template
/// image for the menu bar and the same white silhouette for the app icon.
@MainActor enum CatGlyph {
    static let menu: NSImage = image(side: 17, appIcon: false)
    static func image(side: CGFloat, appIcon: Bool) -> NSImage {
        let image = NSImage(size: NSSize(width: side, height: side), flipped: true) { rect in
            guard let context = NSGraphicsContext.current?.cgContext else { return false }
            context.saveGState(); defer { context.restoreGState() }
            if appIcon {
                context.setFillColor(NSColor(srgbRed: 0.29, green: 0.36, blue: 0.48, alpha: 1).cgColor)
                context.addPath(CGPath(roundedRect: rect.insetBy(dx: side * 0.04, dy: side * 0.04), cornerWidth: side * 0.20, cornerHeight: side * 0.20, transform: nil))
                context.fillPath()
                context.translateBy(x: side * 0.16, y: side * 0.16)
                context.scaleBy(x: side * 0.68 / 52, y: side * 0.68 / 52)
                context.setFillColor(NSColor.white.cgColor)
                context.setStrokeColor(NSColor.white.cgColor)
            } else {
                context.scaleBy(x: side / 52, y: side / 52)
                context.setFillColor(NSColor.black.cgColor)
                context.setStrokeColor(NSColor.black.cgColor)
            }
            context.setLineWidth(3.2); context.setLineJoin(.round)
            for mirrored in [false, true] {
                func point(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: mirrored ? 52 - x : x, y: y) }
                let ear = CGMutablePath()
                ear.move(to: point(7, 22))
                ear.addQuadCurve(to: point(10.5, 5), control: point(6, 8.5))
                ear.addQuadCurve(to: point(24, 10.5), control: point(14, 3.8))
                ear.closeSubpath()
                context.addPath(ear); context.drawPath(using: .fillStroke)
            }
            context.fillEllipse(in: CGRect(x: 5.5, y: 10.5, width: 41, height: 36))
            if appIcon {
                context.setFillColor(NSColor(srgbRed: 0.29, green: 0.36, blue: 0.48, alpha: 1).cgColor)
            } else { context.setBlendMode(.clear) }
            for x in [17.5, 34.5] { context.fillEllipse(in: CGRect(x: x - 3.4, y: 24.6, width: 6.8, height: 8.8)) }
            return true
        }
        image.isTemplate = !appIcon
        return image
    }
}
