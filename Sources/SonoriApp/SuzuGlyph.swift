import AppKit

/// Menu bar mark: a shrine bell (鈴) hanging from a bead cord, one shape per `MenuBarState`.
/// Drawn as vectors in an 18 pt y-down grid so both scales stay crisp; template rendering lets the
/// menu bar pick the foreground, so each state differs in shape rather than colour.
@MainActor enum SuzuGlyph {
    static let side: CGFloat = 18
    private static var cache: [MenuBarState: NSImage] = [:]

    static func image(for state: MenuBarState) -> NSImage {
        if let image = cache[state] { return image }
        let image = NSImage(size: NSSize(width: side, height: side), flipped: true) { _ in
            draw(state)
            return true
        }
        image.isTemplate = true
        image.accessibilityDescription = state.accessibilityText
        cache[state] = image
        return image
    }

    private static let center = NSPoint(x: 9, y: 11.3)
    private static let lineWidth: CGFloat = 1.3

    private static func draw(_ state: MenuBarState) {
        NSColor.black.set()
        if state == .speaking {
            // The bell swings from the top bead; ripples spread on the side it swings away from.
            NSGraphicsContext.saveGraphicsState()
            let swing = NSAffineTransform()
            swing.translateX(by: 9, yBy: 1.1)
            swing.rotate(byDegrees: -8)
            swing.translateX(by: -9, yBy: -1.1)
            swing.concat()
            drawBell(slit: true)
            NSGraphicsContext.restoreGraphicsState()
            stroke(ripple(chordX: 2.9, halfChord: 1.8, radius: 2.6))
            stroke(ripple(chordX: 1.3, halfChord: 3, radius: 4.6))
            return
        }
        switch state {
        case .quiet: drawBell(slit: true)
        case .pending:
            drawBell(slit: true)
            circle(NSPoint(x: 15.3, y: 3), 2.1).fill()
        case .paused:
            drawBell(slit: false)
            stroke(segment(NSPoint(x: 7.7, y: 11.4), NSPoint(x: 7.7, y: 14.8)))
            stroke(segment(NSPoint(x: 10.3, y: 11.4), NSPoint(x: 10.3, y: 14.8)))
        case .doNotDisturb:
            drawBeads()
            circle(center, 5.2 + lineWidth / 2).fill()
            erase { stroke(slit) }
            circle(NSPoint(x: 15, y: 3.2), 2.6).fill()
            erase { circle(NSPoint(x: 16.4, y: 2.2), 2.1).fill() }
        case .speaking: break
        }
    }

    private static func drawBell(slit withSlit: Bool) {
        drawBeads()
        stroke(circle(center, 5.2))
        if withSlit { stroke(slit) }
    }

    private static func drawBeads() {
        for y in [1.1, 2.9, 4.7] { circle(NSPoint(x: 9, y: y), 0.85).fill() }
    }

    private static var slit: NSBezierPath { segment(NSPoint(x: 7, y: 14), NSPoint(x: 11, y: 14)) }

    private static func erase(_ body: () -> Void) {
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current?.compositingOperation = .clear
        body()
        NSGraphicsContext.restoreGraphicsState()
    }

    private static func stroke(_ path: NSBezierPath) {
        path.lineWidth = lineWidth
        path.lineCapStyle = .round
        path.stroke()
    }

    private static func circle(_ c: NSPoint, _ r: CGFloat) -> NSBezierPath {
        NSBezierPath(ovalIn: NSRect(x: c.x - r, y: c.y - r, width: r * 2, height: r * 2))
    }

    private static func segment(_ a: NSPoint, _ b: NSPoint) -> NSBezierPath {
        let path = NSBezierPath()
        path.move(to: a)
        path.line(to: b)
        return path
    }

    /// An arc bulging left whose vertical chord sits at `chordX`, centred on the bell's waist.
    private static func ripple(chordX: CGFloat, halfChord: CGFloat, radius: CGFloat) -> NSBezierPath {
        let spread = asin(halfChord / radius) * 180 / .pi
        let path = NSBezierPath()
        path.appendArc(withCenter: NSPoint(x: chordX + (radius * radius - halfChord * halfChord).squareRoot(), y: center.y),
                       radius: radius, startAngle: 180 - spread, endAngle: 180 + spread, clockwise: false)
        return path
    }
}
