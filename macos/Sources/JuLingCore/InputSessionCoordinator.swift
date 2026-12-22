import AppKit
import JuLingModels

public struct InputResult {
    public var handled = false
    public var commit: String?
    public var status: String?
    public var launchPhrases = false
    public var discard = false
}

public final class InputSessionCoordinator {
    public let engine: JuLingEngineClient
    public private(set) var english = false
    private var tracker = ShiftToggleTracker()
    private let secureInputChecker: () -> Bool

    public init(engine: JuLingEngineClient, secureInputChecker: @escaping () -> Bool) {
        self.engine = engine
        self.secureInputChecker = secureInputChecker
    }

    public func reset() {
        tracker.reset()
        engine.clear()
    }

    private func discard() -> InputResult {
        reset()
        return InputResult(discard: true)
    }

    public func finish() -> InputResult {
        guard !secureInputChecker() else { return discard() }
        defer { reset() }
        guard engine.preedit != nil else { return InputResult() }
        let first = engine.press(13)
        return InputResult(commit: first ?? engine.press(13))
    }

    public func toggleLanguage() -> InputResult {
        let result = finish()
        if !result.discard { english.toggle() }
        return result
    }

    private func shiftReleased() -> InputResult {
        if engine.preedit != nil, engine.mixedInput {
            guard engine.wants(16) else { return InputResult() }
            engine.press(16)
            return InputResult(handled: true)
        }
        guard engine.preedit != nil || engine.canSwitchLanguage else { return InputResult() }
        var result = toggleLanguage()
        result.handled = !result.discard
        if result.handled {
            result.status = english ? "英" : "中"
        }
        return result
    }

    public func handle(keyCode: CGKeyCode, flags: NSEvent.ModifierFlags, flagsChanged: Bool,
                       repeating: Bool = false) -> InputResult {
        guard !secureInputChecker() else { return discard() }
        let caps = flags.contains(.capsLock)
        if flagsChanged {
            let capsChanged = tracker.capsLockChanged(keyCode, flags)
            if tracker.flagsChanged(keyCode, flags) { return shiftReleased() }
            if capsChanged {
                return InputResult(status: engine.widthLabel + (caps ? " · 大寫" : ""))
            }
            return InputResult()
        }
        tracker.keyDown()
        var result = keyDown(keyCode, flags, repeating: repeating)
        // 組字中的按鍵若放給應用程式，未確認的整段文字會被蓋掉。
        if !result.handled, engine.preedit != nil {
            if flags.contains(.command) { return finish() }
            result.handled = true
        }
        return result
    }

    private func keyDown(_ keyCode: CGKeyCode, _ flags: NSEvent.ModifierFlags, repeating: Bool) -> InputResult {
        let caps = flags.contains(.capsLock)
        guard let k = KeyMapper.map(keyCode, flags) else { return InputResult() }
        if !k.option && k.ctrl && k.shift && k.vk == 0xBA {
            return InputResult(handled: true, launchPhrases: !repeating)
        }
        if k.option && !k.ctrl && k.shift && k.vk == 71 {
            if !repeating {
                engine.toggleSimplified()
                return InputResult(handled: true, status: engine.simplified ? "簡體" : "繁體")
            }
            return InputResult(handled: true)
        }
        if !k.option && k.shift && !k.ctrl && k.vk == 32 {
            if !repeating { engine.toggleWidth() }
            return InputResult(handled: true, status: engine.widthLabel + (caps ? " · 大寫" : ""))
        }
        guard !english else { return InputResult() }
        if k.option {
            guard !k.ctrl else { return InputResult() }
            let mappedVK = (k.vk == 0xBA && !k.shift) ? KeyMapper.optionSemicolonVK : k.vk
            guard engine.wants(mappedVK, shift: k.shift, ctrl: true) else { return InputResult() }
            return InputResult(handled: true, commit: engine.press(mappedVK, shift: k.shift, ctrl: true))
        }
        guard engine.wants(k.vk, shift: k.shift, ctrl: k.ctrl) else { return InputResult() }
        if repeating && (k.vk == 13 || k.vk == 0xBA) { return InputResult(handled: true) }
        return InputResult(handled: true, commit: engine.press(k.vk, shift: k.shift, ctrl: k.ctrl))
    }

    public func selectCandidate(_ index: Int) -> InputResult {
        guard !secureInputChecker() else { return discard() }
        let model = PopupViewParser.parse(engine.popupText(), horizontal: engine.horizontal)
        guard model.rows.indices.contains(index) else { return InputResult() }
        tracker.keyDown()
        if model.isPhrases {
            let current = model.rows.firstIndex(where: \.selected) ?? 0
            let delta = index - current
            let moveKey: UInt16 = delta >= 0 ? 40 : 38
            for _ in 0..<abs(delta) {
                engine.press(moveKey)
            }
            guard engine.wants(13) else { return InputResult() }
            return InputResult(handled: true, commit: engine.press(13))
        }
        if model.passive { engine.press(9) }
        if model.grid, let group = model.selectedGroup {
            let steps = index / CandidateViewModel.groupLength - group
            for _ in 0..<abs(steps) { engine.press(9, shift: steps < 0) }
        }
        let vk = UInt16(49 + index % CandidateViewModel.groupLength)
        guard engine.wants(vk) else { return InputResult() }
        return InputResult(handled: true, commit: engine.press(vk))
    }
}
