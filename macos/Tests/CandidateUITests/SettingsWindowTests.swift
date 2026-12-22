import AppKit
import SwiftUI
import XCTest
@testable import JuLingModels
@testable import JuLingSettings

@MainActor
final class SettingsWindowTests: XCTestCase {
    private func makeController(
        _ tab: JuLingSettingsTab = .general, _ backend: MockSettingsBackend = MockSettingsBackend()
    ) -> SettingsWindowController {
        SettingsWindowController(backend: backend, initialTab: tab, dialogs: MockFileDialogs())
    }

    func testWindowSizeAndInitialTab() throws {
        let controller = JuLingSettingsLauncher.makeWindowController(
            backend: MockSettingsBackend(), initialTab: .library
        )
        let window = try XCTUnwrap(controller.window)
        XCTAssertEqual(window.frame.size, NSSize(width: 900, height: 640))
        XCTAssertEqual(window.minSize, NSSize(width: 740, height: 540))
        XCTAssertEqual(window.title, "句翎注音設定")
        XCTAssertEqual((controller as? SettingsWindowController)?.model.tab, .library)
    }

    func testClosingWithUnsavedPhraseSwitchesToLibrary() {
        let controller = makeController(.about)
        XCTAssertTrue(controller.confirmClose())
        controller.model.library.draft.title = "改到一半"
        XCTAssertFalse(controller.confirmClose())
        XCTAssertEqual(controller.model.tab, .library)
        XCTAssertEqual(controller.model.library.prompt, .unsaved(.closeWindow))
    }

    func testArrowKeysMoveBetweenTabs() {
        let model = makeController().model
        model.moveTab(-1)
        XCTAssertEqual(model.tab, .general)
        model.moveTab(1)
        XCTAssertEqual(model.tab, .candidates)
        model.moveTab(9)
        XCTAssertEqual(model.tab, .about)
    }

    func testMenuProvidesStandardEditingShortcuts() {
        _ = NSApplication.shared
        let target = NSObject()
        let menu = SettingsMenu.make(tabTarget: target, selectTab: #selector(NSObject.isEqual(_:)))
        var actions: [String: Selector] = [:]
        for item in menu.items.flatMap({ $0.submenu?.items ?? [] }) where !item.keyEquivalent.isEmpty {
            if item.keyEquivalentModifierMask == .command { actions[item.keyEquivalent] = item.action }
        }
        XCTAssertEqual(actions["c"], #selector(NSText.copy(_:)))
        XCTAssertEqual(actions["v"], #selector(NSText.paste(_:)))
        XCTAssertEqual(actions["x"], #selector(NSText.cut(_:)))
        XCTAssertEqual(actions["a"], #selector(NSText.selectAll(_:)))
        XCTAssertEqual(actions["z"], Selector(("undo:")))
        XCTAssertEqual(actions["w"], #selector(NSWindow.performClose(_:)))
        XCTAssertEqual(actions["q"], #selector(NSApplication.terminate(_:)))
    }

    func testOpenSettingsSignalAcceptsOnlyKnownTabs() {
        func tab(_ object: Any?, _ info: [AnyHashable: Any]? = nil) -> JuLingSettingsTab? {
            OpenSettingsSignal.tab(in: Notification(
                name: JuLingPaths.openSettingsNotification, object: object, userInfo: info
            ))
        }
        XCTAssertEqual(tab(nil, ["tab": "library"]), .library)
        XCTAssertEqual(tab("about"), .about)
        XCTAssertNil(tab(nil, ["tab": "/Applications/Evil.app"]))
        XCTAssertNil(tab(nil))
    }

    func testOnlyOneSettingsProcessHoldsTheLock() {
        let path = NSTemporaryDirectory() + "juling-lock-\(UUID().uuidString)"
        defer { try? FileManager.default.removeItem(atPath: path) }
        var first: SettingsInstanceLock?
        guard case .acquired(let lock) = SettingsInstanceLock.acquire(at: path) else {
            return XCTFail("第一個行程應取得鎖")
        }
        first = lock
        withExtendedLifetime(first) {
            guard case .heldByAnother = SettingsInstanceLock.acquire(at: path) else {
                return XCTFail("第二個行程不應取得鎖")
            }
        }
        guard case .unavailable = SettingsInstanceLock.acquire(at: "/不存在/lock") else {
            return XCTFail("鎖檔開不了時應回報無法使用")
        }
    }

    func testReleasedLockCanBeAcquiredAgain() {
        let path = NSTemporaryDirectory() + "juling-lock-\(UUID().uuidString)"
        defer { try? FileManager.default.removeItem(atPath: path) }
        guard case .acquired(let first) = SettingsInstanceLock.acquire(at: path) else {
            return XCTFail("第一個行程應取得鎖")
        }
        first.release()
        guard case .acquired(let second) = SettingsInstanceLock.acquire(at: path) else {
            return XCTFail("放開後應可立刻重新取得")
        }
        // 第二次 release 不可關到已被 second 重用的同號 descriptor。
        first.release()
        withExtendedLifetime(second) {
            guard case .heldByAnother = SettingsInstanceLock.acquire(at: path) else {
                return XCTFail("重複放開不應影響新的持有者")
            }
        }
        second.release()
        second.release()
    }

    private func makeInstallingApp(
        _ backend: MockSettingsBackend, lockPath: String, terminate: @escaping () -> Void
    ) async throws -> (SettingsAppDelegate, SettingsWindowController) {
        backend.outcome = .updateAvailable(
            tag: "v0.8.0", downloadedDMGPath: URL(fileURLWithPath: "/tmp/JuLing-IME-macOS.dmg")
        )
        guard case .acquired(let lock) = SettingsInstanceLock.acquire(at: lockPath) else {
            throw JuLingBackendError("測試鎖取得失敗")
        }
        let controller = makeController(.about, backend)
        let delegate = SettingsAppDelegate(
            controller: controller, backend: backend, lock: lock,
            checksForUpdates: false, terminate: terminate
        )
        await controller.model.update.check()
        backend.forgetCalls()
        return (delegate, controller)
    }

    func testInstallReleasesLockBeforeRelaunchThenTerminates() async throws {
        _ = NSApplication.shared
        let path = NSTemporaryDirectory() + "juling-lock-\(UUID().uuidString)"
        defer { try? FileManager.default.removeItem(atPath: path) }
        let backend = MockSettingsBackend()
        var terminations = 0
        var lockWasFree = false
        backend.whileRelaunching = {
            if case .acquired = SettingsInstanceLock.acquire(at: path) { lockWasFree = true }
        }
        let (delegate, controller) = try await makeInstallingApp(
            backend, lockPath: path, terminate: { terminations += 1 }
        )
        backend.whileInstalling = {
            controller.model.tab = .library
            XCTAssertEqual(controller.model.tab, .about)
            XCTAssertFalse(controller.confirmClose())
            XCTAssertFalse(controller.window?.isVisible == true)
            XCTAssertEqual(delegate.applicationShouldTerminate(NSApp), .terminateCancel)
        }

        await controller.model.update.installDownloadedUpdate()

        XCTAssertEqual(backend.calls, ["install JuLing-IME-macOS.dmg", "relaunch about"])
        XCTAssertTrue(lockWasFree)
        XCTAssertEqual(terminations, 1)
        controller.model.library.draft.title = "改到一半"
        XCTAssertEqual(delegate.applicationShouldTerminate(NSApp), .terminateNow)
    }

    func testFailedRelaunchKeepsTheLockAndShowsReason() async throws {
        let path = NSTemporaryDirectory() + "juling-lock-\(UUID().uuidString)"
        defer { try? FileManager.default.removeItem(atPath: path) }
        let backend = MockSettingsBackend()
        backend.relaunchFailure = JuLingBackendError("找不到新版")
        let (delegate, controller) = try await makeInstallingApp(
            backend, lockPath: path, terminate: { XCTFail("重開失敗不應結束") }
        )

        await controller.model.update.installDownloadedUpdate()

        XCTAssertEqual(controller.model.update.failureTitle, "已安裝，但沒有重新開啟")
        guard case .finished(.failed(let message)) = controller.model.update.state else {
            return XCTFail("應顯示失敗狀態")
        }
        XCTAssertTrue(message.contains("找不到新版"))
        withExtendedLifetime(delegate) {
            guard case .heldByAnother = SettingsInstanceLock.acquire(at: path) else {
                return XCTFail("舊行程仍在，單一實例鎖應拿回")
            }
        }
        XCTAssertTrue(controller.confirmClose())
    }

    /// 只在設定 `JULING_SNAPSHOT_DIR` 時輸出圖檔，供人工檢查畫面；視窗不會出現在桌面上。
    func testWriteSnapshots() async throws {
        let directory = try Snapshot.directory()
        let dmg = URL(fileURLWithPath: "/tmp/JuLing-IME-macOS.dmg")
        let shots: [(String, JuLingSettingsTab, NSSize, (SettingsModel) async -> Void)] = [
            ("general", .general, SettingsWindowController.initialSize, {
                $0.preferences.set(.horizontal, true)
            }),
            ("candidates", .candidates, SettingsWindowController.initialSize, { _ in }),
            ("library", .library, SettingsWindowController.initialSize, { $0.library.select(1) }),
            ("library-repair", .library, SettingsWindowController.minimumSize, { _ in }),
            ("library-errors", .library, SettingsWindowController.minimumSize, {
                $0.library.select(0)
                $0.library.draft.title = ""
                $0.library.draft.code = "bye"
                $0.library.save()
            }),
            ("library-batch", .library, SettingsWindowController.initialSize, {
                $0.library.toggleCheck(0)
                $0.library.toggleCheck(1)
            }),
            ("diagnostics", .diagnostics, SettingsWindowController.initialSize, {
                $0.diagnostics.loadIfNeeded()
            }),
            ("about", .about, SettingsWindowController.initialSize, { await $0.update.check() }),
            ("general-min", .general, SettingsWindowController.minimumSize, {
                $0.preferences.set(.horizontal, true)
            }),
            ("library-batch-min", .library, SettingsWindowController.minimumSize, {
                $0.library.toggleCheckAll()
                $0.library.starChecked(true)
            }),
            ("diagnostics-min", .diagnostics, SettingsWindowController.minimumSize, {
                $0.diagnostics.refresh()
            }),
            ("about-min", .about, SettingsWindowController.minimumSize, { await $0.update.check() }),
            ("about-installing-min", .about, SettingsWindowController.minimumSize, { model in
                await model.update.check()
                Task { await model.update.installDownloadedUpdate() }
            }),
            ("about-relaunch-failed-min", .about, SettingsWindowController.minimumSize, { model in
                await model.update.check()
                model.update.onInstalled = { throw JuLingBackendError("無法重新啟動新版句翎設定") }
                await model.update.installDownloadedUpdate()
            }),
        ]
        let appearances: [(String, NSAppearance.Name, Bool)] = [
            ("light", .aqua, false), ("dark", .darkAqua, false),
            ("light-hc", .aqua, true), ("dark-hc", .darkAqua, true),
        ]
        defer { Theme.highContrastOverride = nil }
        for (suffix, appearance, highContrast) in appearances {
            Theme.highContrastOverride = highContrast
            let sheet = NSHostingView(rootView: ImportSheet(
                preview: ImportPreviewModel(added: 12, skipped: 3, token: ""), confirm: {}, cancel: {}
            ))
            sheet.appearance = NSAppearance(named: appearance)
            sheet.frame.size = sheet.fittingSize
            sheet.layoutSubtreeIfNeeded()
            try Snapshot.write(
                Snapshot.bitmap(sheet), to: directory.appendingPathComponent("sheet-\(suffix).png")
            )
            for (name, tab, size, prepare) in shots {
                let backend = MockSettingsBackend()
                backend.outcome = .updateAvailable(tag: "v0.8.0", downloadedDMGPath: dmg)
                backend.whileInstalling = { try? await Task.sleep(nanoseconds: 1_000_000_000) }
                let controller = makeController(tab, backend)
                let window = try XCTUnwrap(controller.window)
                window.appearance = NSAppearance(named: appearance)
                window.setContentSize(size)
                await prepare(controller.model)
                window.layoutIfNeeded()
                try await Task.sleep(nanoseconds: 180_000_000)
                let view = try XCTUnwrap(window.contentView)
                view.layoutSubtreeIfNeeded()
                try Snapshot.write(
                    Snapshot.bitmap(view),
                    to: directory.appendingPathComponent("settings-\(name)-\(suffix).png")
                )
            }
        }
    }
}
