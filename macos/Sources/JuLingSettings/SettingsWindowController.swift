import AppKit
import JuLingModels
import SwiftUI

@MainActor
final class SettingsWindowController: NSWindowController, NSWindowDelegate {
    static let initialSize = NSSize(width: 900, height: 640)
    static let minimumSize = NSSize(width: 740, height: 540)

    let model: SettingsModel

    init(
        backend: any SettingsBackendProtocol, initialTab: JuLingSettingsTab,
        dialogs: (any FileDialogs)? = nil
    ) {
        let panels = PanelFileDialogs()
        model = SettingsModel(backend: backend, dialogs: dialogs ?? panels, initialTab: initialTab)
        let window = NSWindow(
            contentRect: NSRect(origin: .zero, size: Self.initialSize),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered,
            defer: true
        )
        super.init(window: window)
        panels.window = window

        let hosting = NSHostingController(rootView: SettingsRootView(model: model))
        // 預設會依內容改寫視窗大小與最小尺寸，這裡由視窗自己決定。
        hosting.sizingOptions = []
        window.contentViewController = hosting
        window.title = "句翎注音設定"
        window.titleVisibility = .hidden
        window.titlebarAppearsTransparent = true
        window.backgroundColor = Theme.paneColor
        window.isReleasedWhenClosed = false
        window.tabbingMode = .disallowed
        window.setFrame(NSRect(origin: .zero, size: Self.initialSize), display: false)
        window.minSize = Self.minimumSize
        window.center()
        window.delegate = self
        model.library.onCloseConfirmed = { [weak window] in window?.close() }
        model.library.onInstallUpdateConfirmed = { [weak self] in
            guard let self else { return }
            self.model.tab = .about
            Task { await self.model.update.installDownloadedUpdate() }
        }
        model.update.confirmBeforeInstall = { [weak self] in self?.confirmBeforeInstall() ?? false }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("不支援從 nib 建立") }

    func present(_ tab: JuLingSettingsTab?) {
        if let tab { model.tab = tab }
        if window?.isMiniaturized == true { window?.deminiaturize(nil) }
        NSApp.activate(ignoringOtherApps: true)
        showWindow(nil)
        window?.makeKeyAndOrderFront(nil)
        window?.orderFrontRegardless()
    }

    func windowDidBecomeKey(_ notification: Notification) {
        model.preferences.reload()
    }

    func windowShouldClose(_ sender: NSWindow) -> Bool { confirmClose() }

    /// 話術寫到一半時先帶到話術庫問要不要儲存。
    func confirmClose() -> Bool {
        // 安裝途中關掉行程，新版就不會重開。
        if model.update.isInstalling { return false }
        if model.library.canCloseNow() { return true }
        model.tab = .library
        return false
    }

    /// 開始安裝更新前先處理未儲存的話術；儲存或捨棄後切回關於頁續裝，不關閉視窗。
    func confirmBeforeInstall() -> Bool {
        if model.update.isInstalling { return false }
        if model.library.canInstallUpdateNow() { return true }
        model.tab = .library
        return false
    }
}
