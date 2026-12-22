import AppKit

let output = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
let iconset = output.appendingPathComponent("AppIcon.iconset")
try FileManager.default.createDirectory(at: iconset, withIntermediateDirectories: true)

func render(_ text: String, pixels: Int, menu: Bool) throws -> NSBitmapImageRep {
    guard let bitmap = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: pixels, pixelsHigh: pixels,
        bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
        colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0
    ), let context = NSGraphicsContext(bitmapImageRep: bitmap) else {
        throw CocoaError(.fileWriteUnknown)
    }
    NSGraphicsContext.saveGraphicsState()
    defer { NSGraphicsContext.restoreGraphicsState() }
    NSGraphicsContext.current = context
    let size = CGFloat(pixels)
    let rect = NSRect(x: 0, y: 0, width: size, height: size)
    let inset = menu ? size / 32 : 0
    let radius = size * 14 / 64
    let background = NSBezierPath(roundedRect: rect.insetBy(dx: inset, dy: inset),
                                  xRadius: radius, yRadius: radius)
    let orange = NSColor(srgbRed: 217 / 255, green: 119 / 255, blue: 6 / 255, alpha: 1)
    (menu ? NSColor.black : orange).setFill()
    background.fill()
    if menu {
        NSColor.white.setStroke()
        background.lineWidth = 2 * inset
        background.stroke()
    }
    let font = NSFont(name: "PingFangTC-Semibold", size: size * (menu ? 0.74 : 0.55))
    guard let font else { throw CocoaError(.fileReadUnknown) }
    let label = NSAttributedString(string: text, attributes: [.font: font, .foregroundColor: NSColor.white])
    let line = CTLineCreateWithAttributedString(label)
    let bounds = CTLineGetImageBounds(line, context.cgContext)
    context.cgContext.textPosition = CGPoint(x: rect.midX - bounds.midX, y: rect.midY - bounds.midY)
    CTLineDraw(line, context.cgContext)
    if menu { bitmap.size = NSSize(width: 16, height: 16) }
    return bitmap
}

for size in [16, 32, 128, 256, 512] {
    for scale in [1, 2] {
        let suffix = scale == 1 ? "" : "@2x"
        let name = "icon_\(size)x\(size)\(suffix).png"
        let bitmap = try render("句", pixels: size * scale, menu: false)
        guard let png = bitmap.representation(using: .png, properties: [:]) else {
            throw CocoaError(.fileWriteUnknown)
        }
        try png.write(to: iconset.appendingPathComponent(name))
    }
}

for (mode, text) in [("tra", "句"), ("sim", "簡"), ("eng", "英")] {
    let reps = try [16, 32].map { try render(text, pixels: $0, menu: true) }
    guard let tiff = NSBitmapImageRep.tiffRepresentationOfImageReps(in: reps) else {
        throw CocoaError(.fileWriteUnknown)
    }
    try tiff.write(to: output.appendingPathComponent("menu-\(mode).tiff"))
}
