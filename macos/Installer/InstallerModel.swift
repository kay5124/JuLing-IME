import Foundation

struct InstallerFailure: LocalizedError {
    let errorDescription: String?
    init(_ message: String) { errorDescription = message }
}

struct InstallerPackage {
    static let launcherName = "句翎注音.app"
    static let launcherID = "com.juling.inputmethod.JuLing.Launcher"

    let launcher: URL

    /// 先複製出來並移除下載標記再執行；直接執行會再被 Gatekeeper 擋一次。
    func stage(in directory: URL) throws -> URL {
        let staged = directory.appendingPathComponent(Self.launcherName, isDirectory: true)
        try Self.run("/usr/bin/ditto", [launcher.path, staged.path], failure: "無法準備安裝檔案，請確認磁碟空間。")
        try Self.run("/usr/bin/xattr", ["-drs", "com.apple.quarantine", staged.path], failure: "無法準備安裝檔案。")
        try Self.run("/usr/bin/codesign", ["--verify", "--deep", "--strict",
                                           "-R=identifier \"\(Self.launcherID)\"", staged.path],
                     failure: "安裝檔案不完整，請重新下載。")
        return staged
    }

    func install() throws {
        let fm = FileManager.default
        let work = fm.temporaryDirectory.appendingPathComponent("juling-installer-\(UUID().uuidString)", isDirectory: true)
        try fm.createDirectory(at: work, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
        defer { try? fm.removeItem(at: work) }
        let staged = try stage(in: work)
        try Self.run(staged.appendingPathComponent("Contents/MacOS/JuLingLauncher").path, [],
                     failure: "沒有安裝完成，請再試一次。")
    }

    private static func run(_ executable: String, _ arguments: [String], failure: String) throws {
        let task = Process()
        task.executableURL = URL(fileURLWithPath: executable)
        task.arguments = arguments
        task.standardOutput = FileHandle.nullDevice
        task.standardError = FileHandle.nullDevice
        do { try task.run() } catch { throw InstallerFailure(failure) }
        task.waitUntilExit()
        guard task.terminationStatus == 0 else { throw InstallerFailure(failure) }
    }
}

@MainActor
final class InstallerModel: ObservableObject {
    enum Step: Equatable { case ready, installing, done, failed(String) }

    @Published private(set) var step: Step
    let version: String
    let installedVersion: String?
    private let install: @Sendable () throws -> Void

    init(version: String, installedVersion: String?, step: Step = .ready, install: @escaping @Sendable () throws -> Void) {
        self.version = version
        self.installedVersion = installedVersion
        self.step = step
        self.install = install
    }

    var isUpdate: Bool {
        guard let installedVersion else { return false }
        return version.compare(installedVersion, options: .numeric) == .orderedDescending
    }

    func start() async {
        switch step {
        case .ready, .failed: break
        case .installing, .done: return
        }
        step = .installing
        let install = install
        let result = await Task.detached { Result { try install() } }.value
        switch result {
        case .success: step = .done
        case .failure(let error): step = .failed(error.localizedDescription)
        }
    }
}
