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

    if menu {
        // Template 圖示：透明底＋黑色圓角外框描邊＋黑色文字（依 macOS 深淺色選單列自動反色）
        context.cgContext.clear(rect)
        let strokeWidth = max(1.0, size / 16.0)
        let inset = strokeWidth * 0.8
        let radius = size * 0.22
        let border = NSBezierPath(
            roundedRect: rect.insetBy(dx: inset, dy: inset),
            xRadius: radius,
            yRadius: radius
        )
        NSColor.black.setStroke()
        border.lineWidth = strokeWidth
        border.stroke()

        let font = NSFont(name: "PingFangTC-Medium", size: size * 0.60)
            ?? NSFont.systemFont(ofSize: size * 0.60, weight: .medium)
        let label = NSAttributedString(string: text, attributes: [.font: font, .foregroundColor: NSColor.black])
        let line = CTLineCreateWithAttributedString(label)
        let bounds = CTLineGetImageBounds(line, context.cgContext)
        context.cgContext.textPosition = CGPoint(x: rect.midX - bounds.midX, y: rect.midY - bounds.midY)
        CTLineDraw(line, context.cgContext)
        bitmap.size = NSSize(width: 16, height: 16)
    } else {
        let radius = size * 14 / 64
        let background = NSBezierPath(roundedRect: rect, xRadius: radius, yRadius: radius)
        let orange = NSColor(srgbRed: 217 / 255, green: 119 / 255, blue: 6 / 255, alpha: 1)
        orange.setFill()
        background.fill()

        let font = NSFont(name: "PingFangTC-Semibold", size: size * 0.55)
            ?? NSFont.systemFont(ofSize: size * 0.55, weight: .semibold)
        let label = NSAttributedString(string: text, attributes: [.font: font, .foregroundColor: NSColor.white])
        let line = CTLineCreateWithAttributedString(label)
        let bounds = CTLineGetImageBounds(line, context.cgContext)
        context.cgContext.textPosition = CGPoint(x: rect.midX - bounds.midX, y: rect.midY - bounds.midY)
        CTLineDraw(line, context.cgContext)
    }
    return bitmap
}

func validateTemplateAlpha(_ bitmap: NSBitmapImageRep) throws {
    guard let data = bitmap.bitmapData else { throw CocoaError(.fileReadCorruptFile) }
    var transparent = 0
    var opaque = 0
    let total = bitmap.pixelsWide * bitmap.pixelsHigh
    for y in 0..<bitmap.pixelsHigh {
        for x in 0..<bitmap.pixelsWide {
            let alpha = data[y * bitmap.bytesPerRow + x * 4 + 3]
            if alpha < 32 { transparent += 1 }
            else if alpha >= 180 { opaque += 1 }
        }
    }
    guard transparent > total / 5 && opaque > total / 10 else {
        throw NSError(
            domain: "JuLingIcons",
            code: 1,
            userInfo: [NSLocalizedDescriptionKey: "選單列 Template 圖示必須同時含透明底與清晰前景（transparent=\(transparent), opaque=\(opaque), total=\(total)）"]
        )
    }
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
    let reps = try [16, 32].map { pixels -> NSBitmapImageRep in
        let rep = try render(text, pixels: pixels, menu: true)
        try validateTemplateAlpha(rep)
        return rep
    }
    guard let tiff = NSBitmapImageRep.tiffRepresentationOfImageReps(in: reps) else {
        throw CocoaError(.fileWriteUnknown)
    }
    try tiff.write(to: output.appendingPathComponent("menu-\(mode).tiff"))
}
