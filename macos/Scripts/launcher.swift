import AppKit
import Carbon
import Foundation

final class LauncherApp {
    private static let imeBundleID = "com.juling.inputmethod.JuLing"
    private let fm = FileManager.default
    private let installDir = FileManager.default.homeDirectoryForCurrentUser
        .appendingPathComponent("Library/Input Methods", isDirectory: true)
    private var installedIME: URL { installDir.appendingPathComponent("JuLing.app", isDirectory: true) }
    private var embeddedIME: URL? {
        Bundle.main.resourceURL?.appendingPathComponent("JuLing.app", isDirectory: true)
    }

    private func showAlert(title: String, message: String, style: NSAlert.Style = .informational) {
        let alert = NSAlert()
        alert.alertStyle = style
        alert.messageText = title
        alert.informativeText = message
        alert.addButton(withTitle: "好")
        NSApp.activate(ignoringOtherApps: true)
        alert.runModal()
    }

    private func runProcess(_ executable: String, _ arguments: [String]) -> (Int32, String) {
        let task = Process()
        task.executableURL = URL(fileURLWithPath: executable)
        task.arguments = arguments
        let pipe = Pipe()
        task.standardOutput = pipe
        task.standardError = pipe
        do {
            try task.run()
            task.waitUntilExit()
            let data = pipe.fileHandleForReading.readDataToEndOfFile()
            return (task.terminationStatus, String(data: data, encoding: .utf8) ?? "")
        } catch {
            return (1, error.localizedDescription)
        }
    }

    private func needsInstall(embedded: URL) -> Bool {
        guard fm.fileExists(atPath: installedIME.path) else { return true }
        let installedVersion = Bundle(url: installedIME)?.infoDictionary?["CFBundleShortVersionString"] as? String
        let embeddedVersion = Bundle(url: embedded)?.infoDictionary?["CFBundleShortVersionString"] as? String
        if installedVersion != embeddedVersion { return true }
        let installedBin = installedIME.appendingPathComponent("Contents/MacOS/JuLing")
        let embeddedBin = embedded.appendingPathComponent("Contents/MacOS/JuLing")
        let installedDate = (try? fm.attributesOfItem(atPath: installedBin.path)[.modificationDate] as? Date) ?? .distantPast
        let embeddedDate = (try? fm.attributesOfItem(atPath: embeddedBin.path)[.modificationDate] as? Date) ?? .distantPast
        return embeddedDate > installedDate
    }

    private func installFromEmbedded(_ embedded: URL) -> Bool {
        do {
            try fm.createDirectory(at: installDir, withIntermediateDirectories: true)
        } catch {
            showAlert(title: "無法建立輸入法資料夾", message: error.localizedDescription, style: .critical)
            return false
        }
        let stagingParent = installDir.appendingPathComponent(".juling-launcher-\(UUID().uuidString)", isDirectory: true)
        let staged = stagingParent.appendingPathComponent("JuLing.app", isDirectory: true)
        defer { try? fm.removeItem(at: stagingParent) }
        do {
            try fm.createDirectory(at: stagingParent, withIntermediateDirectories: true)
        } catch {
            showAlert(title: "安裝失敗", message: error.localizedDescription, style: .critical)
            return false
        }
        let (dittoStatus, dittoOut) = runProcess("/usr/bin/ditto", [embedded.path, staged.path])
        guard dittoStatus == 0 else {
            showAlert(title: "複製輸入法失敗", message: dittoOut, style: .critical)
            return false
        }
        let (verifyStatus, verifyOut) = runProcess("/usr/bin/codesign", [
            "--verify", "--deep", "--strict",
            "-R=identifier \"\(Self.imeBundleID)\"",
            staged.path,
        ])
        guard verifyStatus == 0 else {
            showAlert(title: "簽章驗證失敗", message: verifyOut, style: .critical)
            return false
        }
        let helper = staged.appendingPathComponent("Contents/MacOS/JuLingInstall").path
        let (installStatus, installOut) = runProcess(helper, ["install", installedIME.path])
        guard installStatus == 0 else {
            showAlert(title: "安裝句翎注音失敗", message: installOut, style: .critical)
            return false
        }
        return true
    }

    private func ensureEnabled() {
        _ = NSApplication.shared
        _ = TISRegisterInputSource(installedIME as CFURL)
        if let rawList = TISCreateInputSourceList(nil, true)?.takeRetainedValue() as? [TISInputSource] {
            for source in rawList {
                guard let rawID = TISGetInputSourceProperty(source, kTISPropertyInputSourceID) else { continue }
                let id = Unmanaged<CFString>.fromOpaque(rawID).takeUnretainedValue() as String
                if id == Self.imeBundleID || id.hasPrefix(Self.imeBundleID + ".") {
                    _ = TISEnableInputSource(source)
                }
            }
        }
    }

    func run() {
        _ = NSApplication.shared
        NSApp.setActivationPolicy(.regular)

        var freshlyInstalled = false
        if let embedded = embeddedIME, fm.fileExists(atPath: embedded.path) {
            let wasMissing = !fm.fileExists(atPath: installedIME.path)
            if needsInstall(embedded: embedded) {
                guard installFromEmbedded(embedded) else { exit(1) }
                freshlyInstalled = wasMissing
            } else {
                ensureEnabled()
            }
        }

        let settingsExecutable = installedIME.appendingPathComponent("Contents/MacOS/JuLing")
        guard fm.isExecutableFile(atPath: settingsExecutable.path) else {
            showAlert(
                title: "尚未安裝句翎注音輸入法",
                message: "請透過句翎注音安裝映像檔（DMG）重新安裝。",
                style: .warning
            )
            exit(1)
        }

        if freshlyInstalled {
            showAlert(
                title: "句翎注音已安裝並啟用",
                message: "已安裝至 ~/Library/Input Methods/JuLing.app 並註冊輸入法。\n\n接下來將開啟句翎設定；若右上角輸入法清單尚未出現，請到「系統設定 → 鍵盤 → 文字輸入 → 編輯」確認加入「句翎注音」，或重新開啟輸入程式。"
            )
        }

        let task = Process()
        task.executableURL = settingsExecutable
        task.arguments = ["--settings"]
        do {
            try task.run()
        } catch {
            showAlert(title: "無法開啟句翎設定", message: error.localizedDescription, style: .critical)
            exit(1)
        }
        exit(0)
    }
}

LauncherApp().run()
