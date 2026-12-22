import Darwin
import Foundation
import JuLingModels

struct UpdateInstaller {
    final class Pending {
        let stage: URL
        private var lock: Int32
        var preserve = false

        init(stage: URL, lock: Int32) {
            self.stage = stage
            self.lock = lock
        }

        func releaseLock() {
            guard lock >= 0 else { return }
            close(lock)
            lock = -1
        }

        deinit {
            if !preserve { try? FileManager.default.removeItem(at: stage) }
            releaseLock()
        }
    }

    private let fm = FileManager.default
    private let methods: URL
    private let applications: [URL]
    private let launch: (Process) throws -> Void
    private let installHelper: (URL, [String]) throws -> Void
    private let launcherID = JuLingPaths.bundleIdentifier + ".Launcher"
    private let launcherName = "句翎注音.app"
    private let unsafePath = JuLingBackendError("更新路徑不安全，已停止安裝")
    private var target: URL { methods.appendingPathComponent(JuLingPaths.appBundleName) }

    init(methods: URL = JuLingPaths.userInputMethodsDirectory,
         applications: [URL] = [URL(fileURLWithPath: "/Applications"),
                                FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Applications")],
         launch: @escaping (Process) throws -> Void = { try $0.run() },
         installHelper: @escaping (URL, [String]) throws -> Void = { helper, args in
             try UpdateInstaller.run(helper.path, args, "無法安裝輸入法")
         }) {
        self.methods = methods
        self.applications = applications
        self.launch = launch
        self.installHelper = installHelper
    }

    private static func run(_ path: String, _ arguments: [String], _ errorMessage: String) throws {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: path)
        process.arguments = arguments
        process.standardOutput = FileHandle.nullDevice
        let errors = Pipe()
        process.standardError = errors
        try process.run()
        let output = errors.fileHandleForReading.readDataToEndOfFile()
        process.waitUntilExit()
        guard process.terminationStatus == 0 else {
            let detail = String(decoding: output.prefix(1024), as: UTF8.self)
            throw JuLingBackendError(errorMessage + "\n" + detail)
        }
    }

    private func directory(_ url: URL) -> Bool {
        var st = stat()
        return lstat(url.path, &st) == 0 && st.st_mode & S_IFMT == S_IFDIR
    }

    private func privateDirectory(_ parent: URL, prefix: String) throws -> URL {
        let url = parent.appendingPathComponent(prefix + UUID().uuidString)
        guard mkdir(url.path, 0o700) == 0 else { throw POSIXError(POSIXErrorCode(rawValue: errno) ?? .EIO) }
        let fd = open(url.path, O_DIRECTORY | O_NOFOLLOW | O_RDONLY | O_CLOEXEC)
        guard fd >= 0 else { throw unsafePath }
        defer { close(fd) }
        var st = stat()
        guard fstat(fd, &st) == 0, st.st_uid == getuid(), st.st_mode & 0o7777 == 0o700 else { throw unsafePath }
        return url
    }

    private func clean(_ parent: URL, prefixes: [String]) {
        guard directory(parent), let names = try? fm.contentsOfDirectory(atPath: parent.path) else { return }
        for name in names {
            guard let prefix = prefixes.first(where: { name.hasPrefix($0) }),
                  UUID(uuidString: String(name.dropFirst(prefix.count))) != nil else { continue }
            let url = parent.appendingPathComponent(name)
            var st = stat()
            guard lstat(url.path, &st) == 0, st.st_mode & S_IFMT == S_IFDIR,
                  st.st_uid == getuid() else { continue }
            if prefix == ".juling-mount-" {
                let mount = url.appendingPathComponent("volume")
                var volume = stat()
                if lstat(mount.path, &volume) == 0, volume.st_mode & S_IFMT == S_IFDIR,
                   volume.st_dev != st.st_dev { try? detach(mount) }
                rmdir(mount.path)
                rmdir(url.path)
            } else {
                try? fm.removeItem(at: url)
            }
        }
    }

    func begin() throws -> Pending {
        try fm.createDirectory(at: methods, withIntermediateDirectories: true)
        guard directory(methods) else { throw unsafePath }
        let fd = open(methods.appendingPathComponent(".juling-install.lock").path,
                      O_CREAT | O_RDWR | O_CLOEXEC | O_NOFOLLOW, 0o600)
        guard fd >= 0 else { throw unsafePath }
        do {
            var st = stat()
            guard fstat(fd, &st) == 0, st.st_mode & S_IFMT == S_IFREG, st.st_uid == getuid(),
                  st.st_nlink == 1, st.st_mode & 0o7777 == 0o600 else { throw unsafePath }
            guard flock(fd, LOCK_EX | LOCK_NB) == 0 else { throw JuLingBackendError("句翎安裝中，請稍後再試") }
            clean(methods, prefixes: [".juling-update-", ".juling-launcher-", ".juling-mount-"])
            for parent in applications { clean(parent, prefixes: [".juling-launcher-"]) }
            return Pending(stage: try privateDirectory(methods, prefix: ".juling-update-"), lock: fd)
        } catch {
            close(fd)
            throw error
        }
    }

    private func detach(_ mount: URL) throws {
        try Self.run("/usr/bin/hdiutil", ["detach", "-force", mount.path], "無法卸載更新映像檔")
    }

    private func info(_ app: URL) throws -> [String: Any] {
        let contents = app.appendingPathComponent("Contents")
        let plist = contents.appendingPathComponent("Info.plist")
        var st = stat()
        guard directory(app), directory(contents), lstat(plist.path, &st) == 0, st.st_mode & S_IFMT == S_IFREG,
              let dict = try PropertyListSerialization.propertyList(from: Data(contentsOf: plist),
                  format: nil) as? [String: Any] else { throw unsafePath }
        return dict
    }

    private func copy(_ source: URL, to staged: URL, id: String, version: String) throws {
        guard directory(source) else { throw unsafePath }
        try Self.run("/usr/bin/ditto", [source.path, staged.path], "無法複製新版句翎")
        let metadata = try info(staged)
        guard metadata["CFBundleIdentifier"] as? String == id,
              metadata["CFBundleShortVersionString"] as? String == version else {
            throw JuLingBackendError("更新版本或應用程式識別碼不符")
        }
        try Self.run("/usr/bin/codesign", ["--verify", "--deep", "--strict", "-R=identifier \"\(id)\"",
                                         staged.path], "新版句翎簽章驗證失敗")
    }

    private func launcherExists(_ app: URL) throws -> Bool {
        var st = stat()
        if lstat(app.path, &st) != 0 {
            guard errno == ENOENT else { throw unsafePath }
            return false
        }
        guard try info(app)["CFBundleIdentifier"] as? String == launcherID else { throw unsafePath }
        return true
    }

    private func updateLauncher(_ source: URL, version: String) throws {
        let existing = applications.first {
            directory($0) && (try? launcherExists($0.appendingPathComponent(launcherName))) == true
        }
        guard let parent = existing ?? applications.first(where: { candidate in
            if candidate == applications.last, !fm.fileExists(atPath: candidate.path) {
                try? fm.createDirectory(at: candidate, withIntermediateDirectories: false)
            }
            return directory(candidate) && fm.isWritableFile(atPath: candidate.path) &&
                (try? launcherExists(candidate.appendingPathComponent(launcherName))) == false
        }), fm.isWritableFile(atPath: parent.path) else { return }
        let dest = parent.appendingPathComponent(launcherName)
        let temp: URL
        do { temp = try privateDirectory(parent, prefix: ".juling-launcher-") }
        catch let error as POSIXError where [.EACCES, .EPERM, .EROFS].contains(error.code) { return }
        defer { try? fm.removeItem(at: temp) }
        let staged = temp.appendingPathComponent(launcherName)
        try copy(source, to: staged, id: launcherID, version: version)
        let exists = try launcherExists(dest)
        if renamex_np(staged.path, dest.path, UInt32(exists ? RENAME_SWAP : RENAME_EXCL)) != 0 {
            if [EACCES, EPERM, EROFS].contains(errno) { return }
            throw JuLingBackendError("無法替換句翎設定程式")
        }
    }

    func install(_ image: URL, version: String, pending: Pending, checkPath: () throws -> Void) throws {
        let temp = try privateDirectory(methods, prefix: ".juling-mount-")
        let mount = temp.appendingPathComponent("volume")
        defer {
            rmdir(mount.path)
            rmdir(temp.path)
        }
        guard mkdir(mount.path, 0o700) == 0 else { throw unsafePath }
        let fd = open(mount.path, O_DIRECTORY | O_RDONLY | O_NOFOLLOW | O_CLOEXEC)
        guard fd >= 0 else { throw unsafePath }
        close(fd)
        try checkPath()
        try Self.run("/usr/bin/hdiutil", ["attach", "-nobrowse", "-readonly", "-noverify", "-noautoopen",
                                         "-mountpoint", mount.path, image.path], "無法掛載更新映像檔")
        var mounted = true
        defer { if mounted { try? detach(mount) } }
        try checkPath()
        let launcher = mount.appendingPathComponent(launcherName)
        var st = stat()
        let hasLauncher = lstat(launcher.path, &st) == 0
        guard hasLauncher || errno == ENOENT, directory(mount) else { throw unsafePath }
        var parent = mount
        if hasLauncher {
            for component in [launcherName, "Contents", "Resources"] {
                parent = parent.appendingPathComponent(component)
                guard directory(parent) else { throw unsafePath }
            }
        }
        let staged = pending.stage.appendingPathComponent(JuLingPaths.appBundleName)
        try copy(parent.appendingPathComponent(JuLingPaths.appBundleName), to: staged,
                 id: JuLingPaths.bundleIdentifier, version: version)
        let bin = staged.appendingPathComponent("Contents/MacOS")
        let helper = bin.appendingPathComponent("JuLingInstall")
        guard directory(bin), lstat(helper.path, &st) == 0, st.st_mode & S_IFMT == S_IFREG,
              fm.isExecutableFile(atPath: helper.path) else { throw unsafePath }
        try checkPath()
        if hasLauncher { try updateLauncher(launcher, version: version) }
        mounted = false
        try detach(mount)
        pending.preserve = true
        try installHelper(helper, ["install", target.path, "--keep-pid", String(getpid())])
    }

    func relaunch(tab: JuLingSettingsTab, pending: Pending) throws {
        let task = Process()
        task.executableURL = target.appendingPathComponent("Contents/MacOS/JuLing")
        switch tab {
        case .about: task.arguments = ["--about"]
        case .library: task.arguments = ["--phrases"]
        case .diagnostics: task.arguments = ["--diagnostics"]
        case .general, .candidates: task.arguments = ["--settings"]
        }
        try launch(task)
        pending.preserve = false
    }
}
