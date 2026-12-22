import AppKit
import JuLingModels

enum DiagnosticsService {
    private static var processes: [NSRunningApplication] {
        NSRunningApplication.runningApplications(withBundleIdentifier: JuLingPaths.bundleIdentifier)
    }

    static func report(directory: URL, appVersion: String, engineVersion: String) -> DiagnosticsReport {
        let fm = FileManager.default
        let expected = ["phrases", "phrase-groups", "mode", "width", "autoselect", "mixed-input",
                        "prediction", "horizontal", "selection-memory"].map { $0 + ".txt" }
        let backups = (try? fm.contentsOfDirectory(atPath: directory.path))?.filter {
            ($0.hasPrefix("phrases-recovery-") || $0.hasPrefix("phrase-groups-recovery-")) && $0.hasSuffix(".txt")
        } ?? []
        let files = (expected + backups.sorted()).map { name in
            let path = directory.appendingPathComponent(name).path
            let exists = fm.fileExists(atPath: path)
            let detail = exists ? (fm.isReadableFile(atPath: path) ? "可讀取" : "無法讀取") : "尚未建立"
            return DiagnosticFileStatus(name: name, exists: exists, detail: detail)
        }
        let bundle = JuLingPaths.inputMethodBundle(containing: Bundle.main.bundleURL)
        let installed = bundle.path == JuLingPaths.installedAppBundleURL.standardizedFileURL.path
        let writable = fm.isWritableFile(atPath: directory.path)
        let running = processes.map { "\($0.executableURL?.path ?? "JuLing")（PID \($0.processIdentifier)）" }
        return DiagnosticsReport(
            appVersion: appVersion, engineVersion: engineVersion, installPath: bundle.path,
            isInstalledInInputMethods: installed, dataDirectoryPath: directory.path,
            dataDirectoryWritable: writable, runningIMEProcesses: running, fileStatuses: files,
            summary: [installed ? "已安裝" : "目前從其他位置執行", writable ? "資料目錄可寫入" : "請檢查資料目錄"].joined(separator: "，")
        )
    }

    static func restartInputMethod() throws {
        let bundle = JuLingPaths.inputMethodBundle(containing: Bundle.main.bundleURL)
        guard Bundle(url: bundle)?.bundleIdentifier == JuLingPaths.bundleIdentifier else {
            throw JuLingBackendError("請從句翎設定重新啟動輸入法")
        }
        let path = JuLingPaths.executable(in: bundle).path
        func running() -> [NSRunningApplication] {
            processes.filter { $0.executableURL?.standardizedFileURL.path == path }
        }
        let active = running()
        for process in active where !process.terminate() {
            throw JuLingBackendError("無法結束輸入法，請先切換其他輸入來源")
        }
        let deadline = Date().addingTimeInterval(2)
        while active.contains(where: { !$0.isTerminated }) {
            guard Date() < deadline else { throw JuLingBackendError("輸入法尚未結束，請稍後再試") }
            Thread.sleep(forTimeInterval: 0.05)
        }
        if !running().isEmpty { return }
        let task = Process()
        task.executableURL = URL(fileURLWithPath: "/usr/bin/open")
        task.arguments = ["-n", "-g", bundle.path]
        try task.run()
        task.waitUntilExit()
        guard task.terminationStatus == 0 else { throw JuLingBackendError("無法重新啟動輸入法，請登出再登入") }
    }
}
