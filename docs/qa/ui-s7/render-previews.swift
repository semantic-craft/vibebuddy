// Compile with Theme, AXID, SonoriRow, AutoReceiveToggle and AutoReceivePreviews.
import AppKit
import SwiftUI

@main struct RenderPreviews {
    @MainActor static func main() throws {
        _ = NSApplication.shared
        let output = URL(fileURLWithPath: CommandLine.arguments[1])
        for (name, appearance, dark, large) in [
            ("light", NSAppearance.Name.aqua, false, false),
            ("dark", .darkAqua, true, false),
            ("contrast", .accessibilityHighContrastAqua, false, false),
            ("large", .aqua, false, true)
        ] {
            let host = NSHostingView(rootView: AutoReceivePreview()
                .environment(\.colorScheme, dark ? .dark : .light)
                .environment(\.dynamicTypeSize, large ? .accessibility3 : .large))
            host.appearance = NSAppearance(named: appearance)
            let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 530, height: 260), styleMask: [.borderless], backing: .buffered, defer: false)
            window.contentView = host
            RunLoop.main.run(until: Date().addingTimeInterval(0.2))
            host.frame = NSRect(origin: .zero, size: host.fittingSize)
            host.layoutSubtreeIfNeeded()
            guard let bitmap = host.bitmapImageRepForCachingDisplay(in: host.bounds) else { fatalError("No bitmap") }
            host.cacheDisplay(in: host.bounds, to: bitmap)
            try bitmap.representation(using: .png, properties: [:])!.write(to: output.appendingPathComponent("toggle-\(name).png"))
        }
    }
}
