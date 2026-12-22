import AppKit

public struct ShiftToggleTracker {
    private var pending = false
    private var pendingKey: CGKeyCode?
    private var held = false
    private var lastCapsLock: Bool?

    public init() {}

    public mutating func reset() {
        pending = false
        pendingKey = nil
        held = false
    }

    public mutating func keyDown() {
        pending = false
        pendingKey = nil
    }

    public mutating func capsLockChanged(_ key: CGKeyCode, _ flags: NSEvent.ModifierFlags) -> Bool {
        let current = flags.contains(.capsLock)
        defer { lastCapsLock = current }
        if let previous = lastCapsLock {
            return previous != current
        }
        return key == 57 || current
    }

    public mutating func flagsChanged(_ key: CGKeyCode, _ flags: NSEvent.ModifierFlags) -> Bool {
        let mods = flags.intersection([.shift, .control, .option, .command])
        let shiftOnly = mods == [.shift]
        let isShiftDown = flags.contains(.shift)
        defer { held = !mods.isEmpty }

        if key == 57 {
            pending = false
            pendingKey = nil
            return false
        }
        if !mods.subtracting([.shift]).isEmpty {
            pending = false
            pendingKey = nil
            return false
        }
        if shiftOnly {
            if !held {
                pending = true
                pendingKey = key != 0 ? key : nil
            } else if pending, let first = pendingKey, key != 0, key != first {
                // 同時按下左右雙側 Shift 取消單按切換
                pending = false
                pendingKey = nil
            }
            return false
        }
        if !isShiftDown {
            let triggered = pending
            pending = false
            pendingKey = nil
            return triggered
        }
        pending = false
        pendingKey = nil
        return false
    }
}
