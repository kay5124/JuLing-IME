import AppKit

public struct ShiftToggleTracker {
    /// 按住超過這個時間就不算「單按」，與 Rime 的切換時限相同。
    static let tapLimit: TimeInterval = 0.5

    private var pressedAt: TimeInterval = 0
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
        return current
    }

    /// `sincePointer` 是距離上次點滑鼠或捲動的秒數；按住 Shift 選取文字不算單按。
    public mutating func flagsChanged(
        _ key: CGKeyCode, _ flags: NSEvent.ModifierFlags,
        at time: TimeInterval = 0, sincePointer: () -> TimeInterval = { .infinity }
    ) -> Bool {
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
                pressedAt = time
                pendingKey = key != 0 ? key : nil
            } else if pending, let first = pendingKey, key != 0, key != first {
                // 同時按下左右雙側 Shift 取消單按切換
                pending = false
                pendingKey = nil
            }
            return false
        }
        if !isShiftDown {
            let duration = time - pressedAt
            let triggered = pending && duration <= Self.tapLimit && sincePointer() > duration
            pending = false
            pendingKey = nil
            return triggered
        }
        pending = false
        pendingKey = nil
        return false
    }
}
