import AppKit
import CryptoKit
import JuLingModels

private struct Release: Decodable {
    struct Asset: Decodable {
        let name: String
        let state: String
        let size: Int
        let digest: String?
    }

    let tag_name: String
    let draft: Bool
    let prerelease: Bool
    let assets: [Asset]

    func uploaded(_ name: String) throws -> Asset {
        let matches = assets.filter { $0.name == name }
        guard matches.count == 1, let asset = matches.first, asset.state == "uploaded" else {
            throw JuLingBackendError("更新檔尚未備妥或名稱重複")
        }
        return asset
    }
}

private struct VerifiedUpdate {
    let tag: String
    let size: Int
    let digest: String
    let signature: Data
}

final class UpdateService {
    static let publicKeyHex = "04c639fac603fb935495be486952c041c8583dd00beab2f7624fcb3185f238a77c70bf9464266d2642054577a564dee11fbbd4d900fa2326629526fa593d5555ab"
    static let publicKey = Data(stride(from: 0, to: publicKeyHex.count, by: 2).compactMap {
        UInt8(publicKeyHex.dropFirst($0).prefix(2), radix: 16)
    })

    private static let asset = "JuLing-IME-macOS.dmg"
    private static let maximum = 64 * 1024 * 1024
    private let current: String
    private let key: Data
    private let transport: (URL, Int) async throws -> DownloadResponse
    private let open: (URL) -> Bool
    private let store: UpdateStore
    private let installer: UpdateInstaller
    private var pending: UpdateInstaller.Pending?
    private let lock = NSLock()
    private var verified: [URL: VerifiedUpdate] = [:]

    init(current: String, key: Data = UpdateService.publicKey,
         caches: URL = FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Library/Caches"),
         installer: UpdateInstaller = UpdateInstaller(),
         transport: @escaping (URL, Int) async throws -> DownloadResponse = UpdateTransport.load,
         open: @escaping (URL) -> Bool = { NSWorkspace.shared.open($0) }) {
        self.current = current
        self.key = key
        self.transport = transport
        self.open = open
        self.installer = installer
        store = UpdateStore(caches: caches)
    }

    private static func version(_ text: String) -> [UInt32]? {
        let parts = text.split(separator: ".", omittingEmptySubsequences: false)
        guard parts.count == 3 else { return nil }
        let numbers = parts.compactMap { UInt32($0) }
        guard numbers.count == 3, numbers.map({ String($0) }).joined(separator: ".") == text else { return nil }
        return numbers
    }

    static func newer(_ tag: String, _ current: String) -> Bool {
        guard tag.hasPrefix("v"), let release = version(String(tag.dropFirst())),
              let installed = version(current) else { return false }
        return installed.lexicographicallyPrecedes(release)
    }

    static func redirect(_ location: String) -> URL? {
        guard let parts = URLComponents(string: location), parts.scheme == "https",
              parts.user == nil, parts.password == nil, parts.fragment == nil,
              parts.port == nil || parts.port == 443,
              let host = parts.percentEncodedHost, ["release-assets.githubusercontent.com",
                "objects.githubusercontent.com"].contains(host),
              let url = parts.url, url.host == host else { return nil }
        return url
    }

    private func fetch(_ path: String, limit: Int) async throws -> Data {
        guard var url = URL(string: path) else { throw JuLingBackendError("無效的更新網址") }
        for attempt in 0...1 {
            switch try await transport(url, limit) {
            case .body(let data):
                guard data.count <= limit else { throw JuLingBackendError("下載超過大小限制") }
                return data
            case .redirect(let location):
                guard attempt == 0, let target = Self.redirect(location) else {
                    throw JuLingBackendError("更新網址重導不符規定")
                }
                url = target
            }
        }
        throw JuLingBackendError("更新下載失敗")
    }

    func check() async -> UpdateCheckOutcome {
        do { return try await download() }
        catch let error as JuLingBackendError { return .failed(message: error.message) }
        catch { return .failed(message: "無法下載或驗證更新，請稍後再試。") }
    }

    private func download() async throws -> UpdateCheckOutcome {
        let api = "https://api.github.com/repos/kay5124/JuLing-IME/releases/latest"
        let data = try await fetch(api, limit: 1024 * 1024)
        let release = try JSONDecoder().decode(Release.self, from: data)
        let tag = release.tag_name
        guard !release.draft, !release.prerelease, tag.hasPrefix("v"),
              Self.version(String(tag.dropFirst())) != nil, Self.version(current) != nil else {
            throw JuLingBackendError("更新版本無效")
        }
        guard Self.newer(tag, current) else { return .upToDate(currentVersion: current) }
        let dmg = try release.uploaded(Self.asset)
        let sig = try release.uploaded(Self.asset + ".sig")
        guard (512...Self.maximum).contains(dmg.size), sig.size == 64,
              let digest = dmg.digest, digest.hasPrefix("sha256:"), digest.utf8.count == 71,
              digest.dropFirst(7).allSatisfy({ $0.isASCII && $0.isHexDigit }) else {
            throw JuLingBackendError("更新檔大小或雜湊值無效")
        }
        let base = "https://github.com/kay5124/JuLing-IME/releases/download/\(tag)/\(Self.asset)"
        let signature = try await fetch(base + ".sig", limit: 64)
        guard signature.count == 64 else { throw JuLingBackendError("簽章大小無效") }
        let bytes = try await fetch(base, limit: min(dmg.size, Self.maximum))
        let update = VerifiedUpdate(tag: tag, size: dmg.size, digest: digest.dropFirst(7).lowercased(),
                                    signature: signature)
        try verify(bytes, update)
        let url = try store.save(bytes)
        lock.withLock { verified[url] = update }
        return .updateAvailable(tag: tag, downloadedDMGPath: url)
    }

    private func verify(_ data: Data, _ update: VerifiedUpdate) throws {
        guard data.count == update.size, data.count >= 512, data.suffix(512).starts(with: "koly".utf8),
              SHA256.hash(data: data).map({ String(format: "%02x", $0) }).joined() == update.digest else {
            throw JuLingBackendError("更新檔格式或雜湊值不符")
        }
        let publicKey = try P256.Signing.PublicKey(x963Representation: key)
        let signature = try P256.Signing.ECDSASignature(rawRepresentation: update.signature)
        let message = Data("\(update.tag) \(Self.asset) \(update.digest)".utf8)
        guard publicKey.isValidSignature(signature, for: message) else { throw JuLingBackendError("更新驗簽失敗") }
    }

    func verifyAndOpenUpdate(at url: URL) throws {
        guard let update = lock.withLock({ verified[url] }) else { throw JuLingBackendError("未驗證的更新檔") }
        try store.reopen(url, size: update.size, verify: { try verify($0, update) }) { file, _ in
            guard open(file) else { throw JuLingBackendError("無法開啟更新檔") }
        }
    }

    func verifyAndInstallUpdate(at url: URL) throws {
        guard let update = lock.withLock({ verified[url] }) else { throw JuLingBackendError("未驗證的更新檔") }
        let receipt = try installer.begin()
        defer {
            if receipt.preserve {
                lock.withLock { verified[url] = nil }
            }
        }
        try store.reopen(url, size: update.size, verify: { try verify($0, update) }) { file, checkPath in
            try installer.install(file, version: String(update.tag.dropFirst()), pending: receipt, checkPath: checkPath)
            if (try? checkPath()) != nil { _ = unlink(file.path) }
        }
        lock.withLock {
            verified[url] = nil
            pending = receipt
        }
    }

    func relaunchInstalledApp(tab: JuLingSettingsTab) throws {
        try lock.withLock {
            guard let pending else { throw JuLingBackendError("尚未安裝更新") }
            defer { pending.releaseLock() }
            try installer.relaunch(tab: tab, pending: pending)
            self.pending = nil
        }
    }
}
