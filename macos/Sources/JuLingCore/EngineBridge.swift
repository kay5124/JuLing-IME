import CJuLingFFI
import Foundation
import JuLingModels

func takeString(_ value: UnsafeMutablePointer<CChar>?) -> String? {
    guard let value else { return nil }
    defer { juling_string_free(value) }
    return String(validatingUTF8: value)
}

func preferencesChanged() {
    DistributedNotificationCenter.default().postNotificationName(
        JuLingPaths.preferencesChangedNotification, object: nil, userInfo: nil, deliverImmediately: true
    )
}

public struct Preedit {
    public let text: String
    public let selection: NSRange
}

public final class JuLingEngineClient {
    public static let version = String(cString: juling_version())
    private let handle: OpaquePointer?

    public init(dataDirectory: URL = JuLingPaths.defaultDataDirectory) {
        handle = dataDirectory.isFileURL ? juling_engine_new(dataDirectory.path) : nil
        juling_engine_start_memory_writer(handle)
    }

    deinit { juling_engine_free(handle) }

    public func setPrivate(_ value: Bool) { juling_engine_set_private(handle, value) }

    public func wants(_ vk: UInt16, shift: Bool = false, ctrl: Bool = false) -> Bool {
        juling_engine_wants(handle, vk, shift, ctrl)
    }

    @discardableResult
    public func press(_ vk: UInt16, shift: Bool = false, ctrl: Bool = false) -> String? {
        guard let text = takeString(juling_engine_press(handle, vk, shift, ctrl)) else { return nil }
        // 非 Windows 的共用引擎保留原文，僅在確認送字時轉換。
        guard simplified else { return text }
        return text.applyingTransform(StringTransform("Traditional-Simplified"), reverse: false) ?? text
    }

    public var preedit: Preedit? {
        var raw = JuLingPreedit()
        guard juling_engine_preedit(handle, &raw) else { return nil }
        defer { juling_preedit_free(&raw) }
        guard let pointer = raw.text, let text = String(validatingUTF8: pointer),
              raw.start >= 0, raw.start <= raw.end, raw.end <= text.utf16.count else { return nil }
        return Preedit(text: text, selection: NSRange(location: raw.start, length: raw.end - raw.start))
    }

    public func popupText(inline: Bool = true) -> String {
        takeString(juling_engine_popup_text(handle, inline)) ?? ""
    }

    public var view: String { takeString(juling_engine_view(handle)) ?? "" }
    public var widthLabel: String { takeString(juling_engine_width_label(handle)) ?? "" }
    public var simplified: Bool { juling_engine_simplified(handle) }
    public var fullWidth: Bool { juling_engine_full_width(handle) }
    public var autoSelect: Bool { juling_engine_auto_select(handle) }
    public var mixedInput: Bool { juling_engine_mixed_input(handle) }
    public var prediction: Bool { juling_engine_prediction(handle) }
    public var horizontal: Bool { juling_engine_horizontal(handle) }
    public var memoryEnabled: Bool { juling_engine_memory_enabled(handle) }
    public var englishSegment: Bool { juling_engine_english_segment(handle) }
    public var canSwitchLanguage: Bool { juling_engine_can_switch_language(handle) }

    public func clear() { juling_engine_clear(handle) }
    public func refreshMode() { juling_engine_refresh_mode(handle) }

    public func toggleSimplified() {
        juling_engine_toggle(handle)
        preferencesChanged()
    }

    public func toggleWidth() {
        juling_engine_toggle_width(handle)
        preferencesChanged()
    }

    public func toggleAutoSelect() {
        juling_engine_toggle_auto_select(handle)
        preferencesChanged()
    }

    public func toggleMixedInput() {
        juling_engine_toggle_mixed_input(handle)
        preferencesChanged()
    }

    public func togglePrediction() {
        juling_engine_toggle_prediction(handle)
        preferencesChanged()
    }

    public func toggleHorizontal() {
        juling_engine_toggle_horizontal(handle)
        preferencesChanged()
    }

    public func toggleMemory() {
        juling_engine_toggle_memory(handle)
        preferencesChanged()
    }

    public func clearMemory() {
        juling_engine_clear_memory(handle)
        preferencesChanged()
    }
}
