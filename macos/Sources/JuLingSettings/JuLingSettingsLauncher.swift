import AppKit
import JuLingModels

/// 契約佔位實作（由包 2 完整實作原生設定與話術庫視窗入口）。
@MainActor
public enum JuLingSettingsLauncher {
    public static func run(backend: any SettingsBackendProtocol, initialTab: JuLingSettingsTab) {
        _ = (backend, initialTab)
    }

    public static func makeWindowController(
        backend: any SettingsBackendProtocol,
        initialTab: JuLingSettingsTab
    ) -> NSWindowController {
        _ = (backend, initialTab)
        return NSWindowController(window: nil)
    }
}
