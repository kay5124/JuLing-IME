import CryptoKit
import XCTest
import JuLingModels
@testable import JuLingCore

final class UpdateServiceTests: XCTestCase {
    let key = P256.Signing.PrivateKey()
    let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    let asset = "JuLing-IME-macOS.dmg"
    let tag = "v1.10.0"
    var image = Data(repeating: 5, count: 31) + Data("koly".utf8) + Data(repeating: 0, count: 508)
    var opened = [URL]()
    var requests = [String]()
    var signature: Data?
    var metadata: [String: Any] = [:]
    private var methods: URL { root.appendingPathComponent("Input Methods") }
    private var apps: URL { root.appendingPathComponent("Applications") }
    private var systemApps: URL { root.appendingPathComponent("System Applications") }
    private var calls = [[String]]()
    private var launches = 0

    override func setUpWithError() throws {
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: false)
        try sign()
    }

    override func tearDownWithError() throws {
        try FileManager.default.removeItem(at: root)
    }

    func sign() throws {
        let hash = SHA256.hash(data: image).map { String(format: "%02x", $0) }.joined()
        signature = try key.signature(for: Data("\(tag) \(asset) \(hash)".utf8)).rawRepresentation
        let assets: [[String: Any]] = [
            ["name":asset, "size":image.count, "state":"uploaded", "digest":"sha256:\(hash)",
             "browser_download_url":"https://example.invalid/bad"],
            ["name":asset + ".sig", "size":64, "state":"uploaded"]
        ]
        metadata = ["tag_name":tag, "draft":false, "prerelease":false, "assets":assets]
    }

    var service: UpdateService {
        let installer = UpdateInstaller(methods: methods, applications: [systemApps, apps], launch: { [unowned self] task in
            XCTAssertEqual(task.executableURL?.path, self.methods.appendingPathComponent("JuLing.app/Contents/MacOS/JuLing").path)
            XCTAssertEqual(task.arguments, ["--about"])
            self.launches += 1
            if self.launches == 1 { throw JuLingBackendError("模擬首次啟動失敗") }
        }) { [unowned self] helper, args in
            XCTAssertEqual(helper.lastPathComponent, "JuLingInstall")
            XCTAssertTrue(FileManager.default.isExecutableFile(atPath: helper.path))
            XCTAssertFalse(FileManager.default.fileExists(atPath: self.methods.appendingPathComponent("JuLing.app").path))
            let folders = try FileManager.default.contentsOfDirectory(atPath: self.methods.path)
            for name in folders where name.hasPrefix(".juling-mount-") {
                let volume = self.methods.appendingPathComponent(name).appendingPathComponent("volume")
                XCTAssertFalse(FileManager.default.fileExists(atPath: volume.appendingPathComponent("JuLing.app").path))
                XCTAssertFalse(FileManager.default.fileExists(atPath: volume.appendingPathComponent("句翎注音.app").path))
            }
            self.calls.append(args)
        }
        return UpdateService(current: "1.9.9", key: key.publicKey.x963Representation, caches: root, installer: installer, transport: { [unowned self] url, limit in
            self.requests.append(url.absoluteString)
            switch url.lastPathComponent {
            case "latest":
                XCTAssertEqual(limit, 1024 * 1024)
                return .body(try JSONSerialization.data(withJSONObject: self.metadata))
            case self.asset + ".sig":
                XCTAssertEqual(limit, 64)
                return .body(try XCTUnwrap(self.signature))
            default: return .body(self.image)
            }
        }, open: { [unowned self] in self.opened.append($0); return true })
    }

    private func run(_ path: String, _ args: [String]) throws {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: path)
        process.arguments = args
        try process.run()
        process.waitUntilExit()
        guard process.terminationStatus == 0 else { throw JuLingBackendError("測試建置失敗 \(path)") }
    }

    private func makeBundle(_ app: URL, launcher: Bool, version: String) throws {
        let bin = app.appendingPathComponent("Contents/MacOS")
        let fm = FileManager.default
        try fm.createDirectory(at: bin, withIntermediateDirectories: true)
        let name = launcher ? "JuLingLauncher" : "JuLing"
        let info = ["CFBundleIdentifier": JuLingPaths.bundleIdentifier + (launcher ? ".Launcher" : ""),
                    "CFBundleExecutable": name, "CFBundlePackageType": "APPL", "CFBundleShortVersionString": version]
        try PropertyListEncoder().encode(info).write(to: app.appendingPathComponent("Contents/Info.plist"))
        for executable in launcher ? [name] : [name, "JuLingInstall"] {
            try fm.copyItem(at: URL(fileURLWithPath: "/usr/bin/true"), to: bin.appendingPathComponent(executable))
        }
        try run("/usr/bin/codesign", ["--force", "--deep", "--sign", "-", app.path])
    }

    private func downloadDMG(_ updater: UpdateService, version: String = "1.10.0", launcher: String? = nil,
                             symlink: Bool = false) async throws -> URL {
        let volume = root.appendingPathComponent("volume")
        let outer = volume.appendingPathComponent("句翎注音.app")
        if symlink {
            try FileManager.default.createDirectory(at: outer, withIntermediateDirectories: true)
            try FileManager.default.createSymbolicLink(at: outer.appendingPathComponent("Contents"), withDestinationURL: root)
        } else {
            let parent = launcher == nil ? volume : outer.appendingPathComponent("Contents/Resources")
            try makeBundle(parent.appendingPathComponent("JuLing.app"), launcher: false, version: version)
            if let launcher { try makeBundle(outer, launcher: true, version: launcher) }
        }
        let file = root.appendingPathComponent("image.dmg")
        try run("/usr/bin/hdiutil", ["create", "-srcfolder", volume.path, "-fs", "HFS+", "-format", "UDZO", file.path])
        image = try Data(contentsOf: file)
        try sign()
        guard case let .updateAvailable(_, url) = await updater.check() else {
            throw JuLingBackendError("測試映像檔未通過驗簽")
        }
        return url
    }

    func testInstallEmbeddedAndKeepOldBundleUntilRelaunch() async throws {
        let updater = service
        let file = try await downloadDMG(updater, launcher: "1.10.0")
        try updater.verifyAndInstallUpdate(at: file)
        let fm = FileManager.default
        XCTAssertFalse(fm.fileExists(atPath: file.path))
        XCTAssertTrue(fm.fileExists(atPath: apps.appendingPathComponent("句翎注音.app").path))
        XCTAssertEqual(calls, [["install", methods.appendingPathComponent("JuLing.app").path, "--keep-pid", String(getpid())]])
        XCTAssertThrowsError(try updater.verifyAndInstallUpdate(at: file))
        XCTAssertThrowsError(try updater.relaunchInstalledApp(tab: .about))
        XCTAssertTrue(try fm.contentsOfDirectory(atPath: methods.path).contains { $0.hasPrefix(".juling-update-") })
        // 重開失敗後應立即釋放安裝鎖，避免阻擋使用者手動開啟句翎注音。
        let lockFd = open(methods.appendingPathComponent(".juling-install.lock").path, O_RDWR)
        XCTAssertGreaterThanOrEqual(lockFd, 0)
        if lockFd >= 0 {
            XCTAssertEqual(flock(lockFd, LOCK_EX | LOCK_NB), 0)
            close(lockFd)
        }
        try updater.relaunchInstalledApp(tab: .about)
        XCTAssertEqual(launches, 2)
        XCTAssertEqual(try fm.contentsOfDirectory(atPath: methods.path), [".juling-install.lock"])
    }

    func testInstallRootDMG() async throws {
        let updater = service
        let file = try await downloadDMG(updater)
        try updater.verifyAndInstallUpdate(at: file)
        XCTAssertEqual(calls.count, 1)
        XCTAssertTrue(opened.isEmpty)
    }

    func testExistingUserLauncherWinsOverWritableSystemDirectory() async throws {
        let fm = FileManager.default
        try fm.createDirectory(at: systemApps, withIntermediateDirectories: false)
        let installed = apps.appendingPathComponent("句翎注音.app")
        try makeBundle(installed, launcher: true, version: "1.9.9")
        let updater = service
        let file = try await downloadDMG(updater, launcher: "1.10.0")
        try updater.verifyAndInstallUpdate(at: file)
        XCTAssertTrue(try fm.contentsOfDirectory(atPath: systemApps.path).isEmpty)
        XCTAssertEqual(try fm.contentsOfDirectory(atPath: apps.path), ["句翎注音.app"])
        let data = try Data(contentsOf: installed.appendingPathComponent("Contents/Info.plist"))
        let info = try PropertyListDecoder().decode([String: String].self, from: data)
        XCTAssertEqual(info["CFBundleShortVersionString"], "1.10.0")
    }

    func testInstallLockAndCleanupDoNotFollowLinks() throws {
        let fm = FileManager.default
        try fm.createDirectory(at: methods, withIntermediateDirectories: true)
        let lock = methods.appendingPathComponent(".juling-install.lock")
        let link = methods.appendingPathComponent(".juling-update-\(UUID().uuidString)")
        let stale = methods.appendingPathComponent(".juling-launcher-\(UUID().uuidString)")
        try fm.createDirectory(at: stale, withIntermediateDirectories: false)
        try fm.createSymbolicLink(at: link, withDestinationURL: root)
        try fm.createSymbolicLink(at: lock, withDestinationURL: root.appendingPathComponent("elsewhere"))
        let installer = UpdateInstaller(methods: methods, applications: [apps])
        XCTAssertThrowsError(try installer.begin())
        XCTAssertTrue(fm.fileExists(atPath: stale.path))
        try fm.removeItem(at: lock)
        let pending = try installer.begin()
        XCTAssertEqual(try fm.attributesOfItem(atPath: pending.stage.path)[.posixPermissions] as? Int, 0o700)
        XCTAssertFalse(fm.fileExists(atPath: stale.path))
        XCTAssertTrue(fm.fileExists(atPath: link.path))
    }

    func testReopenRejectsChangesDuringCallbackAndHardLinks() throws {
        let store = UpdateStore(caches: root)
        let file = try store.save(image)
        let alias = root.appendingPathComponent("alias")
        try FileManager.default.linkItem(at: file, to: alias)
        XCTAssertThrowsError(try store.reopen(file, size: image.count, verify: { _ in XCTFail() }) { _, _ in XCTFail() })
        try FileManager.default.removeItem(at: alias)
        try store.reopen(file, size: image.count, verify: { XCTAssertEqual($0, image) }) { location, check in
            try FileManager.default.moveItem(at: location, to: alias)
            try image.write(to: location)
            XCTAssertThrowsError(try check())
        }
    }

    func testRejectSymlinkInDMG() async throws {
        let updater = service
        let file = try await downloadDMG(updater, symlink: true)
        XCTAssertThrowsError(try updater.verifyAndInstallUpdate(at: file)) {
            XCTAssertTrue($0.localizedDescription.contains("路徑"))
        }
        XCTAssertTrue(calls.isEmpty)
        XCTAssertEqual(try FileManager.default.contentsOfDirectory(atPath: methods.path), [".juling-install.lock"])
    }

    func testRejectWrongVersionInDMG() async throws {
        let updater = service
        let file = try await downloadDMG(updater, version: "1.9.0")
        XCTAssertThrowsError(try updater.verifyAndInstallUpdate(at: file)) {
            XCTAssertTrue($0.localizedDescription.contains("版本"))
        }
        XCTAssertTrue(calls.isEmpty)
    }

    func testRejectWrongLauncherVersionInDMG() async throws {
        let updater = service
        let file = try await downloadDMG(updater, launcher: "1.9.0")
        XCTAssertThrowsError(try updater.verifyAndInstallUpdate(at: file)) {
            XCTAssertTrue($0.localizedDescription.contains("版本"))
        }
        XCTAssertTrue(calls.isEmpty)
    }

    func testInstallRejectsUnknownFileLockContentionAndChangedBytes() async throws {
        let updater = service
        guard case let .updateAvailable(_, file) = await updater.check() else { return XCTFail() }
        XCTAssertThrowsError(try service.verifyAndInstallUpdate(at: file))
        try FileManager.default.createDirectory(at: methods, withIntermediateDirectories: true)
        let fd = open(methods.appendingPathComponent(".juling-install.lock").path, O_CREAT | O_RDWR, 0o600)
        defer { close(fd) }
        XCTAssertEqual(flock(fd, LOCK_EX | LOCK_NB), 0)
        XCTAssertThrowsError(try updater.verifyAndInstallUpdate(at: file)) {
            XCTAssertTrue($0.localizedDescription.contains("安裝中"))
        }
        XCTAssertEqual(flock(fd, LOCK_UN), 0)
        image[0] ^= 1
        try image.write(to: file)
        XCTAssertThrowsError(try updater.verifyAndInstallUpdate(at: file)) {
            XCTAssertTrue($0.localizedDescription.contains("雜湊"))
        }
        XCTAssertTrue(calls.isEmpty)
    }

    func testKeyMatchesRepo() throws {
        let repo = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
            .deletingLastPathComponent().deletingLastPathComponent()
        let expected = try String(contentsOf: repo.appendingPathComponent("native/updater/public-key.hex"), encoding: .utf8)
        XCTAssertEqual(expected.trimmingCharacters(in: .newlines), UpdateService.publicKeyHex)
        XCTAssertEqual(UpdateService.publicKey.count, 65)
        _ = try P256.Signing.PublicKey(x963Representation: UpdateService.publicKey)
    }

    func testNewer() {
        XCTAssertTrue(UpdateService.newer("v1.10.0", "1.9.9"))
        XCTAssertFalse(UpdateService.newer("v0.7.10", "0.7.10"))
        for tag in ["v1.9.9","v1.9.8","v2.0.0-rc","v2.0.0/..","v02.0.0","v2.0","2.0.0","v2.0.0\n","v2..0"] {
            XCTAssertFalse(UpdateService.newer(tag, "1.9.9"))
        }
    }

    func testRedirectsAndStreaming() async throws {
        for host in ["release-assets.githubusercontent.com", "objects.githubusercontent.com"] {
            XCTAssertNotNil(UpdateService.redirect("https://\(host)/file"))
            XCTAssertNotNil(UpdateService.redirect("https://\(host):443/file"))
        }
        for url in ["http://objects.githubusercontent.com/file","https://objects.githubusercontent.com.evil.com/file",
                    "https://evil.com/https://objects.githubusercontent.com/file","https://objects.githubusercontent.com:8443/file",
                    "https://evil.com@objects.githubusercontent.com/file", "/file"] {
            XCTAssertNil(UpdateService.redirect(url))
        }
        var count = 0
        let loop = UpdateService(current: "1.9.9", caches: root, transport: { _, _ in
            count += 1
            return .redirect("https://objects.githubusercontent.com/file")
        })
        guard case .failed = await loop.check() else { return XCTFail() }
        XCTAssertEqual(count, 2)
        var stream = LimitedBody(limit: 64)
        try stream.append(Data(count: 40))
        try stream.append(Data(count: 24))
        XCTAssertThrowsError(try stream.append(Data(count: 1)))
        XCTAssertEqual(stream.data.count, 64)
    }

    func reject() async throws {
        guard case .failed = await service.check() else { return XCTFail("應拒絕更新") }
        XCTAssertEqual(try FileManager.default.contentsOfDirectory(atPath: root.path), [])
        XCTAssertTrue(opened.isEmpty)
    }

    func testTamperingAndStructure() async throws {
        image[0] ^= 1
        try await reject()
        image[0] ^= 1
        signature = Data(count: 64)
        try await reject()
        signature = Data(count: 65)
        try await reject()
        image[31] = 0
        try sign()
        try await reject()
        image.append(1)
        try await reject()
    }

    func testDoesNotDownloadOldReleaseOrTrustWrongKey() async throws {
        metadata["tag_name"] = "v1.9.9"
        metadata["assets"] = []
        let outcome = await service.check()
        XCTAssertEqual(outcome, .upToDate(currentVersion: "1.9.9"))
        XCTAssertEqual(requests.count, 1)
        try sign()
        metadata["tag_name"] = tag
        signature = try P256.Signing.PrivateKey().signature(for: image).rawRepresentation
        try await reject()
        metadata["tag_name"] = "v2.0.0/.."
        try await reject()
    }

    func testSavingNewUpdateCleansUpPreviousDMGs() async throws {
        let updater = service
        guard case let .updateAvailable(_, firstURL) = await updater.check() else { return XCTFail() }
        guard case let .updateAvailable(_, secondURL) = await updater.check() else { return XCTFail() }
        XCTAssertNotEqual(firstURL, secondURL)
        let fm = FileManager.default
        XCTAssertFalse(fm.fileExists(atPath: firstURL.path))
        XCTAssertTrue(fm.fileExists(atPath: secondURL.path))
        let remaining = try fm.contentsOfDirectory(atPath: secondURL.deletingLastPathComponent().path)
        XCTAssertEqual(remaining, [secondURL.lastPathComponent])
    }

    func testBadMetadata() async throws {
        for field in ["draft","prerelease"] {
            metadata[field] = true
            try await reject()
            metadata[field] = false
        }
        let assets = try XCTUnwrap(metadata["assets"] as? [[String: Any]])
        for invalid in [assets + [assets[0]], assets + [assets[1]], [assets[0]], [assets[1]]] {
            metadata["assets"] = invalid
            try await reject()
        }
        for (i, field, value) in [(0,"size",511 as Any),(0,"size",67108865),(1,"size",63),
                                  (0,"state","new"),(1,"state","new"),(0,"digest","sha256:" + String(repeating:"g",count:64))] {
            var invalid = assets
            invalid[i][field] = value
            metadata["assets"] = invalid
            try await reject()
        }
    }

    func testVerifiedFileAndReopen() async throws {
        let updater = service
        guard case let .updateAvailable(version, url) = await updater.check() else { return XCTFail() }
        XCTAssertEqual(version, tag)
        let base = "https://github.com/kay5124/JuLing-IME/releases/download/\(tag)/\(asset)"
        XCTAssertEqual(requests, ["https://api.github.com/repos/kay5124/JuLing-IME/releases/latest",base + ".sig",base])
        let fm = FileManager.default
        let parent = url.deletingLastPathComponent()
        XCTAssertEqual(try fm.attributesOfItem(atPath: parent.path)[.posixPermissions] as? Int, 0o700)
        XCTAssertEqual(try fm.attributesOfItem(atPath: url.path)[.posixPermissions] as? Int, 0o600)
        XCTAssertEqual(try Data(contentsOf: url), image)
        try updater.verifyAndOpenUpdate(at: url)
        XCTAssertEqual(opened, [url])
        let outside = root.appendingPathComponent("elsewhere.dmg")
        try image.write(to: outside)
        XCTAssertThrowsError(try updater.verifyAndOpenUpdate(at: outside))
        image[0] ^= 1
        try image.write(to: url)
        XCTAssertThrowsError(try updater.verifyAndOpenUpdate(at: url))
        try fm.removeItem(at: url)
        try fm.createSymbolicLink(at: url, withDestinationURL: outside)
        XCTAssertThrowsError(try updater.verifyAndOpenUpdate(at: url))
        XCTAssertEqual(opened, [url])
    }

    func testUnsafeDirectory() async throws {
        let fm = FileManager.default
        let parent = root.appendingPathComponent(JuLingPaths.bundleIdentifier)
        try fm.createDirectory(at: parent, withIntermediateDirectories: false)
        let folder = parent.appendingPathComponent("updates")
        try fm.createSymbolicLink(at: folder, withDestinationURL: root)
        guard case .failed = await service.check() else { return XCTFail() }
        try fm.removeItem(at: folder)
        try fm.createDirectory(at: folder, withIntermediateDirectories: false)
        try fm.setAttributes([.posixPermissions: 0o755], ofItemAtPath: folder.path)
        guard case .failed = await service.check() else { return XCTFail() }
    }
}
