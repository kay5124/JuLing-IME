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
print("已驗證雙平台簽章格式、錯誤私鑰、內容變更、非法檔名與截斷簽章。")
