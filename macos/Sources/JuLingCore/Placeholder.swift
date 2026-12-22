import CJuLingFFI
import Foundation
import JuLingModels

/// 包 1 契約佔位檔（將由包 1 完整實作 EngineBridge、KeyMapper、ShiftToggleTracker、UpdateService、SettingsBackend）。
public enum JuLingCorePlaceholder {
    public static var rustEngineVersion: String {
        String(cString: juling_version())
    }
}
