import AppKit
import Carbon
import Foundation

final class LauncherApp {
    private static let imeBundleID = "com.juling.inputmethod.JuLing"
    private static let launcherID = imeBundleID + ".Launcher"
    private let applications = [URL(fileURLWithPath: "/Applications"),
                                FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Applications")]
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
            let data = pipe.fileHandleForReading.readDataToEndOfFile()
            task.waitUntilExit()
            return (task.terminationStatus, String(data: data, encoding: .utf8) ?? "")
        } catch {
            return (1, error.localizedDescription)
        }
    }

    private func directory(_ url: URL) -> Bool {
        var st = stat()
        return lstat(url.path, &st) == 0 && st.st_mode & S_IFMT == S_IFDIR
    }

    private func acquireLock() -> Int32? {
        guard (try? fm.createDirectory(at: installDir, withIntermediateDirectories: true)) != nil,
              directory(installDir) else { return nil }
        let fd = open(installDir.appendingPathComponent(".juling-install.lock").path,
                      O_CREAT | O_RDWR | O_CLOEXEC | O_NOFOLLOW, 0o600)
        guard fd >= 0 else { return nil }
        var st = stat()
        guard fstat(fd, &st) == 0, st.st_mode & S_IFMT == S_IFREG, st.st_uid == getuid(),
              st.st_nlink == 1, st.st_mode & 0o7777 == 0o600, flock(fd, LOCK_EX | LOCK_NB) == 0 else {
            close(fd)
            return nil
        }
        for parent in [installDir] + applications where directory(parent) {
            let prefix = ".juling-launcher-"
            for name in (try? fm.contentsOfDirectory(atPath: parent.path)) ?? [] where name.hasPrefix(prefix) {
                let url = parent.appendingPathComponent(name)
                guard UUID(uuidString: String(name.dropFirst(prefix.count))) != nil,
                      lstat(url.path, &st) == 0, st.st_uid == getuid(), st.st_mode & S_IFMT == S_IFDIR else { continue }
                try? fm.removeItem(at: url)
            }
        }
        return fd
    }

    private func originalPath(_ url: URL) -> URL? {
        guard let library = dlopen("/System/Library/Frameworks/Security.framework/Security", RTLD_LAZY) else { return nil }
        defer { dlclose(library) }
        guard let symbol = dlsym(library, "SecTranslocateCreateOriginalPathForURL") else { return nil }
        typealias Original = @convention(c) (CFURL, UnsafeMutablePointer<Unmanaged<CFError>?>?) -> Unmanaged<CFURL>?
        guard let result = unsafeBitCast(symbol, to: Original.self)(url as CFURL, nil) else { return nil }
        return result.takeRetainedValue() as URL
    }

    private func launcherExists(_ url: URL) -> Bool? {
        var st = stat()
        guard lstat(url.path, &st) == 0 else { return errno == ENOENT ? false : nil }
        let contents = url.appendingPathComponent("Contents")
        let plist = contents.appendingPathComponent("Info.plist")
        guard directory(url), directory(contents), lstat(plist.path, &st) == 0, st.st_mode & S_IFMT == S_IFREG,
              let data = try? Data(contentsOf: plist),
              let info = try? PropertyListSerialization.propertyList(from: data, format: nil) as? [String: Any],
              info["CFBundleIdentifier"] as? String == Self.launcherID else { return nil }
        return true
    }

    private func launcherTarget() -> URL? {
        let name = "句翎注音.app"
        for parent in applications where directory(parent) {
            let dest = parent.appendingPathComponent(name)
            if launcherExists(dest) == true { return dest }
        }
        for parent in applications {
            if !fm.fileExists(atPath: parent.path) {
                try? fm.createDirectory(at: parent, withIntermediateDirectories: false)
            }
            let dest = parent.appendingPathComponent(name)
            if directory(parent), fm.isWritableFile(atPath: parent.path), launcherExists(dest) == false { return dest }
        }
        return nil
    }

    private func bundleVersion(_ app: URL) -> String? {
        let plist = app.appendingPathComponent("Contents/Info.plist")
        guard let data = try? Data(contentsOf: plist),
              let info = try? PropertyListSerialization.propertyList(from: data, format: nil) as? [String: Any] else {
            return nil
        }
        return info["CFBundleShortVersionString"] as? String
    }

    private func needsBundleReplace(source: URL, target: URL, binaryRelativePath: String) -> Bool {
        guard fm.fileExists(atPath: target.path) else { return true }
        if let installedVersion = bundleVersion(target), let sourceVersion = bundleVersion(source),
           installedVersion != sourceVersion {
            return sourceVersion.compare(installedVersion, options: .numeric) == .orderedDescending
        }
        let installedBin = target.appendingPathComponent(binaryRelativePath)
        let sourceBin = source.appendingPathComponent(binaryRelativePath)
        let installedDate = (try? fm.attributesOfItem(atPath: installedBin.path)[.modificationDate] as? Date) ?? .distantPast
        let sourceDate = (try? fm.attributesOfItem(atPath: sourceBin.path)[.modificationDate] as? Date) ?? .distantPast
        return sourceDate > installedDate
    }

    private func installLauncherIfNeeded() {
        let source = Bundle.main.bundleURL
        let original = originalPath(source) ?? source
        let installed = applications.contains { $0.standardizedFileURL.path == original.deletingLastPathComponent().path }
        guard !installed || source.path.contains("/AppTranslocation/") || source.path.hasPrefix("/Volumes/"),
              let target = launcherTarget(),
              needsBundleReplace(source: source, target: target, binaryRelativePath: "Contents/MacOS/JuLingLauncher") else { return }
        let temp = target.deletingLastPathComponent().appendingPathComponent(".juling-launcher-\(UUID().uuidString)")
        guard mkdir(temp.path, 0o700) == 0 else { return }
        defer { try? fm.removeItem(at: temp) }
        let staged = temp.appendingPathComponent(target.lastPathComponent)
        guard runProcess("/usr/bin/ditto", [source.path, staged.path]).0 == 0,
              runProcess("/usr/bin/xattr", ["-drs", "com.apple.quarantine", staged.path]).0 == 0,
              launcherExists(staged) == true,
              runProcess("/usr/bin/codesign", ["--verify", "--deep", "--strict",
                  "-R=identifier \"\(Self.launcherID)\"", staged.path]).0 == 0,
              let exists = launcherExists(target) else { return }
        if renamex_np(staged.path, target.path, UInt32(exists ? RENAME_SWAP : RENAME_EXCL)) != 0 {
            NSLog("未能安裝句翎設定程式，繼續安裝輸入法（%d）", errno)
        }
    }

    private func needsInstall(embedded: URL) -> Bool {
        needsBundleReplace(source: embedded, target: installedIME, binaryRelativePath: "Contents/MacOS/JuLing")
    }

    private func installFromEmbedded(_ embedded: URL) -> Bool {
        let stagingParent = installDir.appendingPathComponent(".juling-launcher-\(UUID().uuidString)", isDirectory: true)
        let staged = stagingParent.appendingPathComponent("JuLing.app", isDirectory: true)
        guard directory(embedded), mkdir(stagingParent.path, 0o700) == 0 else {
            showAlert(title: "安裝失敗", message: "請確認輸入法來源及安裝目錄權限。", style: .critical)
            return false
        }
        defer { try? fm.removeItem(at: stagingParent) }
        let (dittoStatus, dittoOut) = runProcess("/usr/bin/ditto", [embedded.path, staged.path])
        guard dittoStatus == 0 else {
            showAlert(title: "複製輸入法失敗", message: dittoOut, style: .critical)
            return false
        }
        let (clearStatus, clearOut) = runProcess("/usr/bin/xattr", ["-drs", "com.apple.quarantine", staged.path])
        guard clearStatus == 0 else {
            showAlert(title: "無法準備輸入法", message: clearOut, style: .critical)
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

    private func ensureEnabled(select: Bool = false) {
        _ = NSApplication.shared
        _ = TISRegisterInputSource(installedIME as CFURL)
        if let rawList = TISCreateInputSourceList(nil, true)?.takeRetainedValue() as? [TISInputSource] {
            var modes: [String: TISInputSource] = [:]
            for source in rawList {
                guard let rawID = TISGetInputSourceProperty(source, kTISPropertyInputSourceID) else { continue }
                let id = Unmanaged<CFString>.fromOpaque(rawID).takeUnretainedValue() as String
                if id == Self.imeBundleID || id.hasPrefix(Self.imeBundleID + ".") {
                    _ = TISEnableInputSource(source)
                    modes[id] = source
                }
            }
            if select, let source = modes["com.juling.inputmethod.JuLing.JuLing.zh"] ?? modes[Self.imeBundleID + ".zh"] {
                _ = TISSelectInputSource(source)
            }
        }
    }

    func run() {
        _ = NSApplication.shared
        NSApp.setActivationPolicy(.regular)

        guard let lock = acquireLock() else {
            showAlert(title: "無法開始安裝", message: "請確認安裝目錄權限，或等其他安裝完成後重試。", style: .warning)
            exit(1)
        }
        installLauncherIfNeeded()
        if let embedded = embeddedIME, fm.fileExists(atPath: embedded.path) {
            let wasMissing = !fm.fileExists(atPath: installedIME.path)
            if needsInstall(embedded: embedded) {
                guard installFromEmbedded(embedded) else { exit(1) }
                if wasMissing { ensureEnabled(select: true) }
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

        close(lock)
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
