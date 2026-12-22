import AppKit
import SwiftUI

/// 句翎配色；色值與 `native/editor/src/ui/paint.rs` 的 LIGHT／DARK 相同，跟隨系統深淺色與增加對比。
enum Theme {
    static let pane = dynamic(0xf3efea, 0x1f1c1a, 0xffffff, 0x000000)
    static let back = dynamic(0xfcfbfa, 0x292623, 0xffffff, 0x000000)
    static let field = dynamic(0xfffefd, 0x34302c, 0xffffff, 0x000000)
    static let text = dynamic(0x211d19, 0xf3efea, 0x000000, 0xffffff)
    static let muted = dynamic(0x645c54, 0xbcb3a9, 0x000000, 0xffffff)
    static let border = dynamic(0xd6d0c9, 0x4f4842, 0x000000, 0xffffff)
    static let edge = dynamic(0x8a8177, 0x9b9188, 0x000000, 0xffffff)
    static let accent = dynamic(0x934600, 0xf3b45f, 0x6b3300, 0xffc766)
    static let fill = dynamic(0xf3b04a, 0xefa945, 0x6b3300, 0xffc766)
    static let fillHot = dynamic(0xe9a136, 0xf8bd68, 0x4d2500, 0xffd88f)
    static let fillPressed = dynamic(0xd9912a, 0xdb9836, 0x331800, 0xe6b052)
    static let onFill = dynamic(0x241703, 0x241703, 0xffffff, 0x000000)
    static let row = dynamic(0xfbdca6, 0x553d17, 0x6b3300, 0xffc766)
    static let rowHot = dynamic(0xe8e2da, 0x35302b, 0xe8e2da, 0x35302b)
    static let rowPressed = dynamic(0xdcd5cb, 0x453f39, 0xd6d0c9, 0x4f4842)
    static let onRow = dynamic(0x241703, 0xfff3e0, 0xffffff, 0x000000)
    static let onRowMuted = dynamic(0x5c4214, 0xe3cba3, 0xffffff, 0x000000)
    static let danger = dynamic(0xb3261e, 0xffb4ab, 0x8c0009, 0xffb4ab)
    static let ok = dynamic(0x1c6b3f, 0x86d6a6, 0x00391c, 0x86d6a6)
    static let ask = dynamic(0xfdf0da, 0x3d301b, 0xffffff, 0x000000)
    static let alert = dynamic(0xfcebe9, 0x472622, 0xffffff, 0x000000)
    static let brand = Color(nsColor: color(0xd97706))

    static let radius: CGFloat = 10
    static let fieldRadius: CGFloat = 6

    static let heading = Font.system(size: 22, weight: .semibold)
    static let section = Font.system(size: 13, weight: .semibold)
    static let body = Font.system(size: 13)
    static let small = Font.system(size: 12)
    static let badge = Font.system(size: 11, weight: .semibold)

    static let paneColor = dynamicColor(0xf3efea, 0x1f1c1a, 0xffffff, 0x000000)

    private static func dynamic(
        _ light: UInt32, _ dark: UInt32, _ lightContrast: UInt32, _ darkContrast: UInt32
    ) -> Color {
        Color(nsColor: dynamicColor(light, dark, lightContrast, darkContrast))
    }

    private static func dynamicColor(
        _ light: UInt32, _ dark: UInt32, _ lightContrast: UInt32, _ darkContrast: UInt32
    ) -> NSColor {
        NSColor(name: nil) { appearance in
            let isDark = appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
            switch (isDark, usesHighContrast) {
            case (false, false): return color(light)
            case (true, false): return color(dark)
            case (false, true): return color(lightContrast)
            case (true, true): return color(darkContrast)
            }
        }
    }

    /// 測試與截圖用；平常跟隨系統的「增加對比」。
    static var highContrastOverride: Bool?

    private static var usesHighContrast: Bool {
        highContrastOverride ?? NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast
    }

    private static func color(_ rgb: UInt32) -> NSColor {
        NSColor(
            srgbRed: CGFloat(rgb >> 16 & 0xff) / 255,
            green: CGFloat(rgb >> 8 & 0xff) / 255,
            blue: CGFloat(rgb & 0xff) / 255,
            alpha: 1
        )
    }
}
