import AppKit
import SwiftUI

func check(_ condition: @autoclosure () -> Bool, _ message: String) {
    guard !condition() else { return }
    FileHandle.standardError.write(Data("安裝程式檢查失敗：\(message)\n".utf8))
    exit(1)
}

func hasQuarantine(_ url: URL) -> Bool { getxattr(url.path, "com.apple.quarantine", nil, 0, 0, 0) >= 0 }

@MainActor
func render(_ model: InstallerModel, icon: NSImage, dark: Bool, to url: URL) throws {
    let view = NSHostingView(rootView: InstallerView(model: model, icon: icon, close: {}))
    view.appearance = NSAppearance(named: dark ? .darkAqua : .aqua)
    view.frame = CGRect(origin: .zero, size: InstallerView.size)
    let window = NSWindow(contentRect: view.frame, styleMask: .borderless, backing: .buffered, defer: false)
    window.contentView = view
    view.layoutSubtreeIfNeeded()
    let bitmap = view.bitmapImageRepForCachingDisplay(in: view.bounds)!
    view.cacheDisplay(in: view.bounds, to: bitmap)
    try bitmap.representation(using: .png, properties: [:])!.write(to: url)
}

@MainActor
func run() async throws {
    _ = NSApplication.shared
    let launcher = URL(fileURLWithPath: CommandLine.arguments[1])
    let output = URL(fileURLWithPath: CommandLine.arguments[2])
    let fm = FileManager.default

    let marked = output.appendingPathComponent("marked.app")
    try fm.copyItem(at: launcher, to: marked)
    let mark = Array("0083;00000000;Safari;".utf8)
    for path in ["", "Contents/MacOS/JuLingLauncher"] {
        check(setxattr(marked.appendingPathComponent(path).path, "com.apple.quarantine", mark, mark.count, 0, 0) == 0, "無法建立下載標記")
    }
    let good = output.appendingPathComponent("good")
    try fm.createDirectory(at: good, withIntermediateDirectories: false)
    let staged = try InstallerPackage(launcher: marked).stage(in: good)
    check(hasQuarantine(marked), "測試來源應保留下載標記")
    check(!hasQuarantine(staged) && !hasQuarantine(staged.appendingPathComponent("Contents/MacOS/JuLingLauncher")), "下載標記沒有移除")

    try Data("tampered".utf8).write(to: marked.appendingPathComponent("Contents/Resources/AppIcon.icns"))
    let bad = output.appendingPathComponent("bad")
    try fm.createDirectory(at: bad, withIntermediateDirectories: false)
    var rejected = false
    do { _ = try InstallerPackage(launcher: marked).stage(in: bad) } catch { rejected = true }
    check(rejected, "內容被改過的安裝檔必須拒絕")

    let success = InstallerModel(version: "0.10.0", installedVersion: "0.9.0", install: {})
    check(success.isUpdate, "0.9.0 到 0.10.0 應視為更新")
    await success.start()
    check(success.step == .done, "成功後應顯示完成")
    let failure = InstallerModel(version: "0.8.2", installedVersion: nil, install: { throw InstallerFailure("沒有安裝完成，請再試一次。") })
    await failure.start()
    check(failure.step == .failed("沒有安裝完成，請再試一次。"), "失敗時應顯示原因")
    await failure.start()
    check(failure.step == .failed("沒有安裝完成，請再試一次。"), "失敗後應可重試")

    let icon = NSImage(contentsOf: launcher.appendingPathComponent("Contents/Resources/AppIcon.icns"))!
    let states: [(String, InstallerModel)] = [
        ("ready", InstallerModel(version: "0.8.2", installedVersion: nil, install: {})),
        ("update", InstallerModel(version: "0.8.2", installedVersion: "0.8.1", install: {})),
        ("installing", InstallerModel(version: "0.8.2", installedVersion: nil, step: .installing, install: {})),
        ("done", success),
        ("failed", failure),
    ]
    for (name, model) in states {
        for dark in [false, true] {
            try render(model, icon: icon, dark: dark, to: output.appendingPathComponent("\(name)-\(dark ? "dark" : "light").png"))
        }
    }
    print("安裝程式檢查通過")
}

do { try await run() } catch { check(false, error.localizedDescription) }
