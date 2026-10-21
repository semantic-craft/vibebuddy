import AppKit

// Keep one source image and the App's required .icns; temporary sizes are reclaimed.
// swift scripts/generate-app-icon.swift
let root = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
let resources = root.appendingPathComponent("Resources")
let temporary = FileManager.default.temporaryDirectory.appendingPathComponent("sonori-icon-" + UUID().uuidString)
let set = temporary.appendingPathComponent("AppIcon.iconset")
try FileManager.default.createDirectory(at: set, withIntermediateDirectories: true)
defer { try? FileManager.default.removeItem(at: temporary) }
func png(_ source: String, pixels: Int) throws -> Data {
    let image = NSImage(contentsOf: resources.appendingPathComponent(source))!
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: pixels, pixelsHigh: pixels, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    NSGraphicsContext.current?.imageInterpolation = .high
    image.draw(in: NSRect(x: 0, y: 0, width: pixels, height: pixels))
    NSGraphicsContext.restoreGraphicsState()
    return rep.representation(using: .png, properties: [:])!
}
for side in [16, 32, 128, 256, 512] {
    try png("AppIcon.png", pixels: side).write(to: set.appendingPathComponent("icon_\(side)x\(side).png"))
    try png("AppIcon.png", pixels: side * 2).write(to: set.appendingPathComponent("icon_\(side)x\(side)@2x.png"))
}
let process = Process()
process.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
process.arguments = ["-c", "icns", set.path, "-o", resources.appendingPathComponent("AppIcon.icns").path]
try process.run()
process.waitUntilExit()
guard process.terminationStatus == 0 else { throw CocoaError(.fileWriteUnknown) }
