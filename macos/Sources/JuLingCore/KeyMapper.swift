import AppKit

public struct MappedKey: Equatable {
    public let vk: UInt16
    public let shift: Bool
    public let ctrl: Bool
    public let option: Bool

    init(_ vk: UInt16, _ shift: Bool, _ ctrl: Bool, _ option: Bool = false) {
        self.vk = vk
        self.shift = shift
        self.ctrl = ctrl
        self.option = option
    }
}

public enum KeyMapper {
    public static let optionSemicolonVK: UInt16 = 0xFFBA

    private static let codes: [CGKeyCode: UInt16] = [
        0: 65, 11: 66, 8: 67, 2: 68, 14: 69, 3: 70, 5: 71, 4: 72, 34: 73,
        38: 74, 40: 75, 37: 76, 46: 77, 45: 78, 31: 79, 35: 80, 12: 81,
        15: 82, 1: 83, 17: 84, 32: 85, 9: 86, 13: 87, 7: 88, 16: 89, 6: 90,
        29: 48, 18: 49, 19: 50, 20: 51, 21: 52, 23: 53, 22: 54, 26: 55, 28: 56, 25: 57,
        82: 96, 83: 97, 84: 98, 85: 99, 86: 100, 87: 101, 88: 102, 89: 103, 91: 104, 92: 105,
        67: 0x6A, 69: 0x6B, 78: 0x6D, 65: 0x6E, 75: 0x6F,
        27: 0xBD, 24: 0xBB, 33: 0xDB, 30: 0xDD, 42: 0xDC, 41: 0xBA, 39: 0xDE,
        43: 0xBC, 47: 0xBE, 44: 0xBF, 50: 0xC0, 49: 32, 36: 13, 76: 13, 48: 9,
        51: 8, 117: 46, 53: 27, 123: 37, 124: 39, 125: 40, 126: 38, 116: 33, 121: 34
    ]

    public static func map(_ keyCode: CGKeyCode, _ flags: NSEvent.ModifierFlags) -> MappedKey? {
        guard !flags.contains(.command), let vk = codes[keyCode] else { return nil }
        return MappedKey(
            vk,
            flags.contains(.shift),
            flags.contains(.control),
            flags.contains(.option)
        )
    }
}
