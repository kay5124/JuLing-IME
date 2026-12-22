import AppKit
import Carbon
import Foundation

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(1)
}

let args = CommandLine.arguments
guard args.count == 3, ["install", "uninstall", "build"].contains(args[1]) else {
    fail("請透過句翎建置、安裝或解除安裝腳本執行。")
}
let action = args[1]
let target = URL(fileURLWithPath: args[2]).standardizedFileURL
let fm = FileManager.default
let exists = fm.fileExists(atPath: target.path)
guard target.pathExtension == "app", action == "build" || target.lastPathComponent == "JuLing.app",
      (try? fm.destinationOfSymbolicLink(atPath: target.path)) == nil,
      !exists || Bundle(url: target)?.bundleIdentifier == "com.juling.inputmethod.JuLing" else {
    fail("目標不是句翎應用程式，已停止操作。")
}

func processPath(_ pid: pid_t) -> String? {
    var buffer = [CChar](repeating: 0, count: 4096)
    guard proc_pidpath(pid, &buffer, UInt32(buffer.count)) > 0 else { return nil }
    return String(cString: buffer)
}

func stopInputMethod() {
    guard let parent = realpath(target.deletingLastPathComponent().path, nil) else {
        fail("無法確認安裝資料夾。")
    }
    defer { free(parent) }
    let executable = String(cString: parent) + "/JuLing.app/Contents/MacOS/JuLing"
    let count = proc_listallpids(nil, 0)
    guard count > 0 else { fail("無法取得執行中的行程。") }
    var pids = [pid_t](repeating: 0, count: Int(count) + 128)
    let bytes = Int32(pids.count * MemoryLayout<pid_t>.stride)
    let total = proc_listallpids(&pids, bytes)
    guard total > 0, total < pids.count else { fail("無法確認句翎是否執行中。") }
    for pid in pids.prefix(Int(total)) where pid > 1 && processPath(pid) == executable {
        guard kill(pid, SIGTERM) == 0 || errno == ESRCH else { fail("無法關閉句翎，請先切換至其他輸入法。") }
        for _ in 0..<50 where processPath(pid) == executable {
            Thread.sleep(forTimeInterval: 0.1)
        }
        if processPath(pid) == executable { fail("請先結束句翎再重試。") }
    }
}

if exists && action != "build" { stopInputMethod() }
if action == "uninstall" {
    if exists { try fm.removeItem(at: target) }
    exit(0)
}

let source = action == "build" ? URL(fileURLWithPath: "JuLing.app") :
    URL(fileURLWithPath: args[0]).deletingLastPathComponent()
    .deletingLastPathComponent().deletingLastPathComponent()
guard source.lastPathComponent == "JuLing.app", source != target else { fail("安裝來源無效。") }
let flags = UInt32(exists ? RENAME_SWAP : RENAME_EXCL)
guard renamex_np(source.path, target.path, flags) == 0 else {
    fail("無法替換句翎，\(String(cString: strerror(errno)))")
}
func terminateExactExecutables(_ paths: Set<String>) {
    let count = proc_listallpids(nil, 0)
    guard count > 0 else { return }
    var pids = [pid_t](repeating: 0, count: Int(count) + 128)
    let bytes = Int32(pids.count * MemoryLayout<pid_t>.stride)
    let total = proc_listallpids(&pids, bytes)
    guard total > 0, total < pids.count else { return }
    for pid in pids.prefix(Int(total)) where pid > 1 {
        if let path = processPath(pid), paths.contains(path) {
            _ = kill(pid, SIGTERM)
        }
    }
}

func refreshSystemInputMethodCaches() {
    var buf = [CChar](repeating: 0, count: Int(PATH_MAX))
    let len = confstr(_CS_DARWIN_USER_CACHE_DIR, &buf, buf.count)
    if len > 0 {
        let cacheRoot = URL(fileURLWithPath: String(cString: buf), isDirectory: true)
        let dirs = [
            cacheRoot,
            cacheRoot.appendingPathComponent("com.apple.Keyboard-Settings.extension", isDirectory: true),
            cacheRoot.appendingPathComponent("com.apple.TextInputMenuAgent", isDirectory: true),
        ]
        for dir in dirs {
            guard let items = try? fm.contentsOfDirectory(atPath: dir.path) else { continue }
            for name in items where name.hasPrefix("com.apple.IntlDataCache") {
                try? fm.removeItem(at: dir.appendingPathComponent(name))
            }
        }
    }
    terminateExactExecutables([
        "/System/Library/ExtensionKit/Extensions/KeyboardSettings.appex/Contents/MacOS/KeyboardSettings",
        "/System/Library/CoreServices/TextInputMenuAgent.app/Contents/MacOS/TextInputMenuAgent",
    ])
}

if action == "install", ProcessInfo.processInfo.environment["JULING_SKIP_REGISTER"] != "1" {
    refreshSystemInputMethodCaches()
    let lsregister = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister"
    if fm.isExecutableFile(atPath: lsregister) {
        let task = Process()
        task.executableURL = URL(fileURLWithPath: lsregister)
        task.arguments = ["-f", target.path]
        try? task.run()
        task.waitUntilExit()
    }
    _ = NSApplication.shared
    let status = TISRegisterInputSource(target as CFURL)
    if status != noErr { fail("已複製句翎，但註冊失敗（\(status)）。請登出再登入。") }
    let prefix = "com.juling.inputmethod.JuLing"
    for _ in 0..<20 {
        var foundMode = false
        var enabledMode = false
        if let rawList = TISCreateInputSourceList(nil, true)?.takeRetainedValue() as? [TISInputSource] {
            let matches = rawList.compactMap { src -> (String, TISInputSource)? in
                guard let rawID = TISGetInputSourceProperty(src, kTISPropertyInputSourceID) else { return nil }
                let id = Unmanaged<CFString>.fromOpaque(rawID).takeUnretainedValue() as String
                return (id == prefix || id.hasPrefix(prefix + ".")) ? (id, src) : nil
            }.sorted { $0.0.count < $1.0.count }
            for (id, source) in matches {
                let st = TISEnableInputSource(source)
                if id != prefix {
                    foundMode = true
                    if st == noErr { enabledMode = true }
                }
            }
        }
        if foundMode && enabledMode { break }
        Thread.sleep(forTimeInterval: 0.1)
    }
}
