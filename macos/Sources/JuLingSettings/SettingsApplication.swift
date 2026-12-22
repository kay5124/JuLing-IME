import AppKit
import JuLingModels

/// 「開啟設定」通知的內容。只接受白名單頁籤，其他欄位一律忽略。
enum OpenSettingsSignal {
    static let tabKey = "tab"

    static func post(_ tab: JuLingSettingsTab) {
        DistributedNotificationCenter.default().postNotificationName(
            JuLingPaths.openSettingsNotification,
            object: nil,
            userInfo: [tabKey: tab.rawValue],
            deliverImmediately: true
        )
    }

    static func tab(in notification: Notification) -> JuLingSettingsTab? {
        let raw = notification.userInfo?[tabKey] as? String ?? notification.object as? String
        return raw.flatMap(JuLingSettingsTab.init(rawValue:))
    }
}

/// 設定行程的單一實例鎖。輸入法本體與設定共用 bundle ID，不能用執行中的程式清單判斷。
/// 行程結束或當掉時系統會自動放開。
final class SettingsInstanceLock {
    enum Outcome {
        case acquired(SettingsInstanceLock)
        case heldByAnother
        /// 連鎖檔都開不了；仍讓使用者開得了設定。
        case unavailable
    }

    let path: String
    private var descriptor: Int32

    private init(descriptor: Int32, path: String) {
        self.descriptor = descriptor
        self.path = path
    }

    deinit { release() }

    /// 重開新版前要先放開，新行程才拿得到鎖。可重複呼叫。
    func release() {
        guard descriptor >= 0 else { return }
        close(descriptor)
        descriptor = -1
    }

    static var defaultPath: String {
        NSTemporaryDirectory() + "com.juling.ime.settings.lock"
    }

    static func acquire(at path: String = defaultPath) -> Outcome {
        let descriptor = open(path, O_CREAT | O_RDWR | O_CLOEXEC | O_NOFOLLOW, 0o600)
        guard descriptor >= 0 else { return .unavailable }
        if flock(descriptor, LOCK_EX | LOCK_NB) == 0 {
            return .acquired(SettingsInstanceLock(descriptor: descriptor, path: path))
        }
        let isHeld = errno == EWOULDBLOCK
        close(descriptor)
        return isHeld ? .heldByAnother : .unavailable
    }
}

@MainActor
final class SettingsAppDelegate: NSObject, NSApplicationDelegate {
    private let controller: SettingsWindowController
    private var lock: SettingsInstanceLock?
    private let checksForUpdates: Bool
    private let terminate: () -> Void
    private var isRelaunchingAfterUpdate = false

    init(
        controller: SettingsWindowController,
        backend: any SettingsBackendProtocol,
        lock: SettingsInstanceLock?,
        checksForUpdates: Bool,
        terminate: @escaping () -> Void = { NSApp.terminate(nil) }
    ) {
        self.controller = controller
        self.lock = lock
        self.checksForUpdates = checksForUpdates
        self.terminate = terminate
        super.init()
        controller.model.update.onInstalled = { [weak self] in
            try self?.prepareAndRelaunchAfterUpdate(backend: backend, tab: .about)
        }
    }

    func prepareAndRelaunchAfterUpdate(
        backend: any SettingsBackendProtocol, tab: JuLingSettingsTab
    ) throws {
        isRelaunchingAfterUpdate = true
        let lockPath = lock?.path
        lock?.release()
        do {
            try backend.relaunchInstalledApp(tab: tab)
        } catch {
            isRelaunchingAfterUpdate = false
            // 舊行程繼續開著，要把單一實例鎖拿回來。
            if let lockPath, case .acquired(let again) = SettingsInstanceLock.acquire(at: lockPath) {
                lock = again
            }
            throw error
        }
        terminate()
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        DistributedNotificationCenter.default().addObserver(
            self,
            selector: #selector(openSettings(_:)),
            name: JuLingPaths.openSettingsNotification,
            object: nil,
            suspensionBehavior: .deliverImmediately
        )
        controller.present(nil)
        if checksForUpdates {
            Task { await controller.model.update.check() }
        }
    }

    @objc private func openSettings(_ notification: Notification) {
        controller.present(OpenSettingsSignal.tab(in: notification))
    }

    @objc func selectTab(_ sender: NSMenuItem) {
        guard JuLingSettingsTab.allCases.indices.contains(sender.tag) else { return }
        controller.present(JuLingSettingsTab.allCases[sender.tag])
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        if isRelaunchingAfterUpdate { return .terminateNow }
        if controller.model.update.isInstalling { return .terminateCancel }
        guard controller.window?.isVisible == true else { return .terminateNow }
        return controller.confirmClose() ? .terminateNow : .terminateCancel
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows: Bool) -> Bool {
        controller.present(nil)
        return false
    }
}

@MainActor
enum SettingsMenu {
    static func make(tabTarget: AnyObject, selectTab: Selector) -> NSMenu {
        let main = NSMenu()
        let name = JuLingPaths.displayName

        let about = item("關於\(name)", selectTab, "")
        about.target = tabTarget
        about.tag = JuLingSettingsTab.allCases.firstIndex(of: .about) ?? 0
        let hideOthers = item("隱藏其他", #selector(NSApplication.hideOtherApplications(_:)), "h")
        hideOthers.keyEquivalentModifierMask = [.command, .option]
        add(name, to: main, [
            about,
            .separator(),
            item("隱藏\(name)", #selector(NSApplication.hide(_:)), "h"),
            hideOthers,
            item("顯示全部", #selector(NSApplication.unhideAllApplications(_:)), ""),
            .separator(),
            item("結束\(name)設定", #selector(NSApplication.terminate(_:)), "q"),
        ])
        add("檔案", to: main, [
            item("關閉視窗", #selector(NSWindow.performClose(_:)), "w"),
        ])
        add("編輯", to: main, [
            item("還原", Selector(("undo:")), "z"),
            item("重做", Selector(("redo:")), "Z"),
            .separator(),
            item("剪下", #selector(NSText.cut(_:)), "x"),
            item("拷貝", #selector(NSText.copy(_:)), "c"),
            item("貼上", #selector(NSText.paste(_:)), "v"),
            item("刪除", #selector(NSText.delete(_:)), ""),
            item("全選", #selector(NSText.selectAll(_:)), "a"),
        ])
        add("顯示方式", to: main, JuLingSettingsTab.allCases.enumerated().map { position, tab in
            let entry = item(tab.title, selectTab, "\(position + 1)")
            entry.target = tabTarget
            entry.tag = position
            return entry
        })
        NSApp.windowsMenu = add("視窗", to: main, [
            item("縮到最小", #selector(NSWindow.performMiniaturize(_:)), "m"),
            item("縮放", #selector(NSWindow.performZoom(_:)), ""),
        ])
        return main
    }

    @discardableResult
    private static func add(_ title: String, to main: NSMenu, _ items: [NSMenuItem]) -> NSMenu {
        let menu = NSMenu(title: title)
        items.forEach(menu.addItem)
        let holder = NSMenuItem(title: title, action: nil, keyEquivalent: "")
        holder.submenu = menu
        main.addItem(holder)
        return menu
    }

    private static func item(_ title: String, _ action: Selector, _ key: String) -> NSMenuItem {
        NSMenuItem(title: title, action: action, keyEquivalent: key)
    }
}
