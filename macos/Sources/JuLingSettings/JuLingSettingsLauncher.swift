import AppKit
import JuLingModels

/// 原生設定與話術庫視窗的入口。
@MainActor
public enum JuLingSettingsLauncher {
    private static var delegate: SettingsAppDelegate?

    /// 供 `--settings`／`--phrases`／`--about`／`--check-update` 子行程使用；視窗關閉後才返回或結束行程。
    ///
    /// 已有另一個設定行程時，改發 `JuLingPaths.openSettingsNotification`
    /// （`userInfo["tab"]` 為 `JuLingSettingsTab.rawValue`）請它切換頁籤並帶到前景，然後立即返回。
    public static func run(backend: any SettingsBackendProtocol, initialTab: JuLingSettingsTab) {
        var lock: SettingsInstanceLock?
        switch SettingsInstanceLock.acquire() {
        case .acquired(let acquired): lock = acquired
        case .unavailable: break
        case .heldByAnother:
            OpenSettingsSignal.post(initialTab)
            return
        }

        let app = NSApplication.shared
        app.setActivationPolicy(.regular)
        let delegate = SettingsAppDelegate(
            controller: SettingsWindowController(backend: backend, initialTab: initialTab),
            backend: backend,
            lock: lock,
            checksForUpdates: CommandLine.arguments.contains("--check-update")
        )
        self.delegate = delegate
        app.delegate = delegate
        app.mainMenu = SettingsMenu.make(
            tabTarget: delegate, selectTab: #selector(SettingsAppDelegate.selectTab(_:))
        )
        app.run()
    }

    public static func makeWindowController(
        backend: any SettingsBackendProtocol,
        initialTab: JuLingSettingsTab
    ) -> NSWindowController {
        SettingsWindowController(backend: backend, initialTab: initialTab)
    }
}
