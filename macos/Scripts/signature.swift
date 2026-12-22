import CryptoKit
import Foundation

func reject(_ reason: String) -> Never {
    FileHandle.standardError.write(Data((reason + "\n").utf8))
    exit(1)
}

let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
    .deletingLastPathComponent().deletingLastPathComponent()
let allowedFilenames: Set<String> = ["JuLing-IME-macOS.dmg", "JuLing-IME-Setup.exe"]
var targetFile = root.appendingPathComponent("dist/JuLing-IME-macOS.dmg")
var key: URL?
var verifyOnly = false
var arguments = CommandLine.arguments.dropFirst().makeIterator()
while let arg = arguments.next() {
    switch arg {
    case "--key":
        guard let path = arguments.next() else { reject("缺少私鑰路徑。") }
        key = URL(fileURLWithPath: path)
    case "--verify-only": verifyOnly = true
    case "--dmg", "--file":
        guard let path = arguments.next() else { reject("缺少安裝檔路徑。") }
        targetFile = URL(fileURLWithPath: path)
    default: reject("未知參數。")
    }
}
let filename = targetFile.lastPathComponent
guard verifyOnly == (key == nil), allowedFilenames.contains(filename) else {
    reject("請指定 --key <PEM 路徑> 或 --verify-only，並使用 JuLing-IME-macOS.dmg 或 JuLing-IME-Setup.exe。")
}

struct Package: Decodable { let version: String }

func checkSignature() throws {
    let metadata = try Data(contentsOf: root.appendingPathComponent("package.json"))
    let version = try JSONDecoder().decode(Package.self, from: metadata).version
    guard version.wholeMatch(of: #/(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)/#) != nil else {
        reject("版本格式錯誤。")
    }
    let hex = try String(contentsOf: root.appendingPathComponent("native/updater/public-key.hex"), encoding: .utf8)
        .trimmingCharacters(in: .whitespacesAndNewlines)
    guard hex.wholeMatch(of: #/04[0-9a-f]{128}/#) != nil else { reject("公鑰格式錯誤。") }
    var point = Data()
    var index = hex.startIndex
    while index < hex.endIndex {
        let end = hex.index(index, offsetBy: 2)
        guard let byte = UInt8(hex[index..<end], radix: 16) else { reject("公鑰格式錯誤。") }
        point.append(byte)
        index = end
    }
    let publicKey = try P256.Signing.PublicKey(x963Representation: point)
    let size = try targetFile.resourceValues(forKeys: [.fileSizeKey]).fileSize ?? 0
    guard (2...64 * 1024 * 1024).contains(size) else { reject("安裝檔大小超出更新規格。") }
    let hash = SHA256.hash(data: try Data(contentsOf: targetFile)).map { String(format: "%02x", $0) }.joined()
    let message = Data("v\(version) \(filename) \(hash)".utf8)
    let file = targetFile.appendingPathExtension("sig")
    let signature: P256.Signing.ECDSASignature
    if let key {
        let pem = key.path == "/dev/stdin"
            ? String(decoding: FileHandle.standardInput.readDataToEndOfFile(), as: UTF8.self)
            : try String(contentsOf: key, encoding: .utf8)
        let privateKey = try P256.Signing.PrivateKey(pemRepresentation: pem)
        guard privateKey.publicKey.x963Representation == point else { reject("私鑰與更新公鑰不符。") }
        signature = try privateKey.signature(for: message)
    } else {
        let raw = try Data(contentsOf: file)
        guard raw.count == 64 else { reject("簽章必須是 64 位元組。") }
        signature = try P256.Signing.ECDSASignature(rawRepresentation: raw)
    }
    guard publicKey.isValidSignature(signature, for: message) else { reject("簽章驗證失敗。") }
    if !verifyOnly { try signature.rawRepresentation.write(to: file, options: .atomic) }
    print("digest=\(hash)")
    print("signature=\(signature.rawRepresentation.base64EncodedString())")
}

do {
    try checkSignature()
} catch {
    reject("無法完成簽署或驗證，請檢查檔案和金鑰格式。\(error.localizedDescription)")
}
