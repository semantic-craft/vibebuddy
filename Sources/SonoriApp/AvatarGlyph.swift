import AppKit

/// C variant: long-haired girl with headphones and a side hair clip.
/// Mac App/Dock uses the separate B artwork.
/// Alpha-only template rendering lets the actual menu bar choose its foreground.
@MainActor enum AvatarGlyph {
    static let menu: NSImage = {
        let image = NSImage(size: NSSize(width: 17, height: 17))
        for name in ["MenuAvatarTemplate", "MenuAvatarTemplate" + "@" + "2x"] {
            let url = Bundle.module.url(forResource: name, withExtension: "png", subdirectory: "Resources")!
            let representation = NSBitmapImageRep(data: try! Data(contentsOf: url))!
            representation.size = image.size
            image.addRepresentation(representation)
        }
        image.isTemplate = true
        return image
    }()
}
