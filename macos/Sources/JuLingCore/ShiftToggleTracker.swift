import AppKit

public struct ShiftToggleTracker {
    private var pending: CGKeyCode?
    private var held = false

    public init() {}

    public mutating func reset() {
        pending = nil
        held = false
    }

    public mutating func keyDown() { pending = nil }

    public mutating func flagsChanged(_ key: CGKeyCode, _ flags: NSEvent.ModifierFlags) -> Bool {
        let down = flags.contains(.shift)
        defer { held = down }
        guard (key == 56 || key == 60), flags.intersection([.control, .option, .command, .function]).isEmpty else {
            pending = nil
            return false
        }
        if down {
            pending = held ? nil : key
            return false
        }
        defer { pending = nil }
        return pending == key
    }
}
