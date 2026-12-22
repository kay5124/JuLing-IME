import CryptoKit
import Foundation

let fm = FileManager.default
let fixture = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
let scripts = fixture.appendingPathComponent("macos/Scripts")
let updater = fixture.appendingPathComponent("native/updater")
let source = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
let tool = scripts.appendingPathComponent("signature.swift")
let image = fixture.appendingPathComponent("dist/JuLing-IME-macOS.dmg")
let signature = image.appendingPathExtension("sig")
let keys = P256.Signing.PrivateKey()

func run(_ key: P256.Signing.PrivateKey? = nil, file: URL? = nil, expectSuccess: Bool) throws {
    let process = Process()
    let input = Pipe()
    process.executableURL = URL(fileURLWithPath: "/usr/bin/swift")
    var args = [tool.path] + (key == nil ? ["--verify-only"] : ["--key", "/dev/stdin"])
    if let file { args += ["--file", file.path] }
    process.arguments = args
    process.standardInput = input
    try process.run()
    if let key { try input.fileHandleForWriting.write(contentsOf: Data(key.pemRepresentation.utf8)) }
    try input.fileHandleForWriting.close()
    process.waitUntilExit()
    precondition(process.terminationStatus == (expectSuccess ? 0 : 1))
}

try fm.createDirectory(at: scripts, withIntermediateDirectories: true)
defer { try? fm.removeItem(at: fixture) }
try fm.createDirectory(at: updater, withIntermediateDirectories: true)
try fm.createDirectory(at: image.deletingLastPathComponent(), withIntermediateDirectories: true)
try fm.copyItem(at: source.appendingPathComponent("signature.swift"), to: tool)
try Data(#"{"version":"0.7.10"}"#.utf8).write(to: fixture.appendingPathComponent("package.json"))
let hex = keys.publicKey.x963Representation.map { String(format: "%02x", $0) }.joined()
try Data(hex.utf8).write(to: updater.appendingPathComponent("public-key.hex"))
try Data("abc".utf8).write(to: image)
try run(keys, expectSuccess: true)
let raw = try Data(contentsOf: signature)
let message = "v0.7.10 JuLing-IME-macOS.dmg ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
let parsed = try P256.Signing.ECDSASignature(rawRepresentation: raw)
precondition(raw.count == 64 && keys.publicKey.isValidSignature(parsed, for: Data(message.utf8)))
try run(expectSuccess: true)
try run(P256.Signing.PrivateKey(), expectSuccess: false)
try Data("abcd".utf8).write(to: image)
try run(expectSuccess: false)
try raw.dropLast().write(to: signature)
try run(expectSuccess: false)

let exe = fixture.appendingPathComponent("dist/JuLing-IME-Setup.exe")
try Data("MZtest".utf8).write(to: exe)
try run(keys, file: exe, expectSuccess: true)
try run(file: exe, expectSuccess: true)
let badAsset = fixture.appendingPathComponent("dist/other.bin")
try Data("abc".utf8).write(to: badAsset)
try run(keys, file: badAsset, expectSuccess: false)

let repoRoot = source.deletingLastPathComponent().deletingLastPathComponent()
let repoPubHex = try String(contentsOf: repoRoot.appendingPathComponent("native/updater/public-key.hex"), encoding: .utf8)
    .trimmingCharacters(in: .whitespacesAndNewlines)
let repoPubBytes = Data(stride(from: 0, to: repoPubHex.count, by: 2).compactMap {
    UInt8(repoPubHex.dropFirst($0).prefix(2), radix: 16)
})
let repoPub = try P256.Signing.PublicKey(x963Representation: repoPubBytes)
let releaseTest = try String(contentsOf: repoRoot.appendingPathComponent("tests/release.ps1"), encoding: .utf8)
func capture(_ pattern: String, in text: String) -> String? {
    guard let regex = try? NSRegularExpression(pattern: pattern),
          let match = regex.firstMatch(in: text, range: NSRange(text.startIndex..., in: text)),
          let range = Range(match.range(at: 1), in: text) else { return nil }
    return String(text[range])
}
guard let sampleB64 = capture(#"FromBase64String\('([^']+)'\)"#, in: releaseTest),
      let sampleDigest = capture(#"\$digest\s*=\s*'([0-9a-f]{64})'"#, in: releaseTest),
      let sampleSigBytes = Data(base64Encoded: sampleB64),
      sampleSigBytes.count == 64 else {
    preconditionFailure("無法解析 tests/release.ps1 的更新簽章測試樣本")
}
let sampleSig = try P256.Signing.ECDSASignature(rawRepresentation: sampleSigBytes)
let sampleMsg = Data("v0.5.0 JuLing-IME-Setup.exe \(sampleDigest)".utf8)
precondition(repoPub.isValidSignature(sampleSig, for: sampleMsg),
             "tests/release.ps1 的 $sample 簽章與 native/updater/public-key.hex 不符，輪換公鑰時請同步重簽測試樣本")

print("已驗證雙平台簽章格式、錯誤私鑰、內容變更、非法檔名、截斷簽章與 Windows 測試樣本同步。")
