import AppKit

/// 候選窗配色；色值沿用 `native/editor/src/ui/paint.rs` 與 `native/src/popup/render.rs`，一律 0xRRGGBB。
struct CandidatePalette: Equatable {
    var back: UInt32
    var text: UInt32
    var muted: UInt32
    var accent: UInt32
    var border: UInt32
    var select: UInt32
    var onSelect: UInt32
    var onSelectMuted: UInt32
    var hover: UInt32
    var pressed: UInt32
    /// 快捷代碼與分類標籤的底色。
    var badge: UInt32
    var borderWidth: CGFloat

    static let light = CandidatePalette(
        back: 0xfcfbfa,
        text: 0x211d19,
        muted: 0x645c54,
        accent: 0x934600,
        border: 0xd6d0c9,
        select: 0xd97706,
        onSelect: 0x1c1202,
        onSelectMuted: 0x2e1c04,
        hover: 0xf3efea,
        pressed: 0xe8e2da,
        badge: 0xfdf0da,
        borderWidth: 1
    )

    static let dark = CandidatePalette(
        back: 0x292623,
        text: 0xf3efea,
        muted: 0xbcb3a9,
        accent: 0xf3b45f,
        border: 0x4f4842,
        select: 0xf3b04a,
        onSelect: 0x241703,
        onSelectMuted: 0x4d3206,
        hover: 0x35302b,
        pressed: 0x1f1c1a,
        badge: 0x3d301b,
        borderWidth: 1
    )

    static let lightContrast = CandidatePalette(
        back: 0xffffff,
        text: 0x000000,
        muted: 0x000000,
        accent: 0x6b3300,
        border: 0x000000,
        select: 0x6b3300,
        onSelect: 0xffffff,
        onSelectMuted: 0xffffff,
        hover: 0xe8e2da,
        pressed: 0xd6d0c9,
        badge: 0xffffff,
        borderWidth: 2
    )

    static let darkContrast = CandidatePalette(
        back: 0x000000,
        text: 0xffffff,
        muted: 0xffffff,
        accent: 0xffc766,
        border: 0xffffff,
        select: 0xffc766,
        onSelect: 0x000000,
        onSelectMuted: 0x000000,
        hover: 0x35302b,
        pressed: 0x4f4842,
        badge: 0x000000,
        borderWidth: 2
    )

    static func resolve(dark isDark: Bool, highContrast: Bool) -> CandidatePalette {
        switch (isDark, highContrast) {
        case (false, false): return .light
        case (true, false): return .dark
        case (false, true): return .lightContrast
        case (true, true): return .darkContrast
        }
    }

    static func system(for appearance: NSAppearance) -> CandidatePalette {
        resolve(
            dark: appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua,
            highContrast: NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast
        )
    }

    static func color(_ rgb: UInt32) -> NSColor {
        NSColor(
            srgbRed: CGFloat(rgb >> 16 & 0xff) / 255,
            green: CGFloat(rgb >> 8 & 0xff) / 255,
            blue: CGFloat(rgb & 0xff) / 255,
            alpha: 1
        )
    }
}
