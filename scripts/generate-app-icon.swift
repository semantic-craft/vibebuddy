import AppKit

// Raster packaging only. Dock artwork comes from Resources/Artwork (untracked);
// the menu bar template is Resources/MenuAvatar.png (tracked 1024 px alpha mask, generated with agy generate_image).
// swift scripts/generate-app-icon.swift
// iconutil -c icns Resources/AppIcon.iconset -o Resources/AppIcon.icns
let root = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
let resources = root.appendingPathComponent("Resources")
let set = resources.appendingPathComponent("AppIcon.iconset")
try FileManager.default.createDirectory(at: set, withIntermediateDirectories: true)
func png(_ source: String, pixels: Int) throws -> Data {
    let image = NSImage(contentsOf: resources.appendingPathComponent("Artwork/" + source))!
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: pixels, pixelsHigh: pixels, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    NSGraphicsContext.current?.imageInterpolation = .high
    image.draw(in: NSRect(x: 0, y: 0, width: pixels, height: pixels))
    NSGraphicsContext.restoreGraphicsState()
    return rep.representation(using: .png, properties: [:])!
}
for side in [16, 32, 128, 256, 512] {
    try png("Anime-20261015/Mac-B-fullbleed.png", pixels: side).write(to: set.appendingPathComponent("icon_\(side)x\(side).png"))
    try png("Anime-20261015/Mac-B-fullbleed.png", pixels: side * 2).write(to: set.appendingPathComponent("icon_\(side)x\(side)@2x.png"))
}
try png("Anime-20261015/Mac-B-fullbleed.png", pixels: 1024).write(to: resources.appendingPathComponent("AppIcon-1024.png"))
func menuTemplate(pixels: Int) throws -> Data {
    let image = NSImage(contentsOf: resources.appendingPathComponent("MenuAvatar.png"))!
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: pixels, pixelsHigh: pixels, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    image.draw(in: NSRect(x: 0, y: 0, width: pixels, height: pixels))
    NSGraphicsContext.restoreGraphicsState()
    return rep.representation(using: .png, properties: [:])!
}
for (name, pixels) in [("MenuAvatarTemplate.png", 17), ("MenuAvatarTemplate" + "@" + "2x.png", 34)] {
    try menuTemplate(pixels: pixels).write(to: root.appendingPathComponent("Sources/SonoriApp/Resources/" + name))
}
