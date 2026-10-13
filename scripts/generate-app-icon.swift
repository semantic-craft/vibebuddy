import AppKit

// swiftc Sources/SonoriApp/CatGlyph.swift scripts/generate-app-icon.swift -o /tmp/sonori-icon
// /tmp/sonori-icon && iconutil -c icns Resources/AppIcon.iconset -o Resources/AppIcon.icns
@main struct GenerateAppIcon {
    @MainActor static func main() throws {
        let root = URL(fileURLWithPath: FileManager.default.currentDirectoryPath).appendingPathComponent("Resources")
        let set = root.appendingPathComponent("AppIcon.iconset")
        try FileManager.default.createDirectory(at: set, withIntermediateDirectories: true)
        func png(_ pixels: Int) throws -> Data {
            let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: pixels, pixelsHigh: pixels, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
            NSGraphicsContext.saveGraphicsState()
            NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
            CatGlyph.image(side: CGFloat(pixels), appIcon: true).draw(in: NSRect(x: 0, y: 0, width: pixels, height: pixels))
            NSGraphicsContext.restoreGraphicsState()
            return rep.representation(using: .png, properties: [:])!
        }
        for side in [16, 32, 128, 256, 512] {
            try png(side).write(to: set.appendingPathComponent("icon_\(side)x\(side).png"))
            try png(side * 2).write(to: set.appendingPathComponent("icon_\(side)x\(side)@2x.png"))
        }
        try png(1024).write(to: root.appendingPathComponent("AppIcon-1024.png"))
    }
}
