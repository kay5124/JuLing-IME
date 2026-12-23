import AppKit
import Carbon
import Foundation

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(1)
}

let args = CommandLine.arguments
guard [3, 5].contains(args.count), ["install", "uninstall", "build"].contains(args[1]) else {
    fail("請透過句翎建置、安裝或解除安裝腳本執行。")
}
let action = args[1]
let keepPid: pid_t?
if args.count == 5 {
    guard action == "install", args[3] == "--keep-pid",
          let pid = pid_t(args[4]), pid > 1, pid == getppid() else {
        fail("僅可保留啟動安裝的行程。")
    }
    keepPid = pid
} else {
    keepPid = nil
}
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

let inputMethodExecutable = "/JuLing.app/Contents/MacOS/JuLing"
let retiredExecutable = inputMethodExecutable + ".retired"
let settingsExecutable = "/JuLing.app/Contents/Helpers/JuLingSettings.app/Contents/MacOS/JuLingSettings"

func matchesJuLingExecutable(_ path: String, parentDir: String, extraApp: String?) -> Bool {
    let executables = [inputMethodExecutable, retiredExecutable, settingsExecutable]
    guard let suffix = executables.first(where: { path.hasSuffix($0) }) else {
        return false
    }
    let parent = String(path.dropLast(suffix.count))
    if parent == parentDir || parent + "/JuLing.app" == extraApp { return true }
    for prefix in [parentDir + "/.juling-install.", parentDir + "/.juling-launcher-",
                   parentDir + "/.juling-update-"] where path.hasPrefix(prefix) {
        let mid = path.dropFirst(prefix.count).dropLast(suffix.count)
        if !mid.isEmpty && !mid.contains("/") { return true }
    }
    return false
}

func matchingJuLingPids(parentDir: String, extraApp: String?) -> [pid_t] {
    let selfPid = getpid()
    var found = Set<pid_t>()

    let count = proc_listallpids(nil, 0)
    guard count > 0 else { fail("無法取得執行中的行程。") }
    var pids = [pid_t](repeating: 0, count: Int(count) + 128)
    let bytes = Int32(pids.count * MemoryLayout<pid_t>.stride)
    let total = proc_listallpids(&pids, bytes)
    guard total > 0, total < pids.count else { fail("無法確認句翎是否執行中。") }
    for pid in pids.prefix(Int(total)) where pid > 1 && pid != selfPid && pid != keepPid {
        if let path = processPath(pid),
           matchesJuLingExecutable(path, parentDir: parentDir, extraApp: extraApp) {
            found.insert(pid)
        }
    }

    // 若舊版 bundle 已被 RENAME_SWAP 並刪除，proc_pidpath 會回傳 ENOENT；
    // 透過 NSRunningApplication 依 bundleIdentifier + 原始 executableURL 補抓殘留行程。
    let identifiers = ["com.juling.inputmethod.JuLing", "com.juling.inputmethod.JuLing.Settings"]
    for app in identifiers.flatMap({ NSRunningApplication.runningApplications(withBundleIdentifier: $0) }) {
        let pid = app.processIdentifier
        guard pid > 1, pid != selfPid, pid != keepPid else { continue }
        if let execPath = app.executableURL?.standardizedFileURL.path,
           matchesJuLingExecutable(execPath, parentDir: parentDir, extraApp: extraApp) {
            found.insert(pid)
        }
    }
    return Array(found).sorted()
}

func stopInputMethod(extraApp: String? = nil) {
    guard let parent = realpath(target.deletingLastPathComponent().path, nil) else {
        fail("無法確認安裝資料夾。")
    }
    defer { free(parent) }
    let parentDir = String(cString: parent)
    for pid in matchingJuLingPids(parentDir: parentDir, extraApp: extraApp) {
        guard kill(pid, SIGTERM) == 0 || errno == ESRCH else { fail("無法關閉句翎，請先切換至其他輸入法。") }
        for _ in 0..<50 {
            if kill(pid, 0) != 0 && errno == ESRCH { break }
            Thread.sleep(forTimeInterval: 0.1)
        }
        if kill(pid, 0) == 0 || errno != ESRCH {
            fail("請先結束句翎再重試。")
        }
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
let swappedOldApp: String? = {
    guard let resolved = realpath(source.path, nil) else { return nil }
    defer { free(resolved) }
    return String(cString: resolved)
}()
let flags = UInt32(exists ? RENAME_SWAP : RENAME_EXCL)
guard renamex_np(source.path, target.path, flags) == 0 else {
    fail("無法替換句翎，\(String(cString: strerror(errno)))")
}
// 系統會依檔案編號把換到暫存路徑的舊版重新叫起來，占住輸入法連線，讓新舊兩版同時執行。
// 先把舊執行檔改名讓它無法再啟動，再終止替換空檔中已經重生的行程。
if action == "install" {
    if exists {
        let old = source.path + "/Contents/MacOS/JuLing"
        guard rename(old, old + ".retired") == 0 || errno == ENOENT else {
            fail("已更新句翎，但舊版無法停用。請登出再登入。")
        }
    }
    stopInputMethod(extraApp: swappedOldApp)
}
func terminateExactExecutables(_ paths: Set<String>, forceKillPaths: Set<String> = []) {
    let count = proc_listallpids(nil, 0)
    guard count > 0 else { return }
    var pids = [pid_t](repeating: 0, count: Int(count) + 128)
    let bytes = Int32(pids.count * MemoryLayout<pid_t>.stride)
    let total = proc_listallpids(&pids, bytes)
    guard total > 0, total < pids.count else { return }
    for pid in pids.prefix(Int(total)) where pid > 1 {
        if let path = processPath(pid), paths.contains(path) {
            _ = kill(pid, forceKillPaths.contains(path) ? SIGKILL : SIGTERM)
        }
    }
}

func refreshSystemInputMethodCaches() {
    var buf = [CChar](repeating: 0, count: Int(PATH_MAX))
    let len = confstr(_CS_DARWIN_USER_CACHE_DIR, &buf, buf.count)
    if len > 0 {
        let cacheRoot = URL(fileURLWithPath: String(cString: buf), isDirectory: true)
        var dirs = [cacheRoot]
        if let children = try? fm.contentsOfDirectory(
            at: cacheRoot,
            includingPropertiesForKeys: [.isDirectoryKey],
            options: [.skipsHiddenFiles]
        ) {
            for child in children {
                if (try? child.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) == true {
                    dirs.append(child)
                }
            }
        }
        for dir in dirs {
            guard let items = try? fm.contentsOfDirectory(atPath: dir.path) else { continue }
            for name in items where name.hasPrefix("com.apple.IntlDataCache") {
                try? fm.removeItem(at: dir.appendingPathComponent(name))
            }
        }
    }
    let switcherCache = fm.homeDirectoryForCurrentUser.appendingPathComponent("Library/Caches/com.apple.tiswitcher.cache")
    try? fm.removeItem(at: switcherCache)
    let switcherExe = "/System/Library/CoreServices/TextInputSwitcher.app/Contents/MacOS/TextInputSwitcher"
    var targets: Set<String> = [
        "/System/Library/CoreServices/TextInputMenuAgent.app/Contents/MacOS/TextInputMenuAgent",
        switcherExe,
    ]
    // 系統設定開著時不可終止 KeyboardSettings，否則系統設定畫面會跳「Extension process 鍵盤 exited」
    if NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.systempreferences").isEmpty {
        targets.insert("/System/Library/ExtensionKit/Extensions/KeyboardSettings.appex/Contents/MacOS/KeyboardSettings")
    }
    terminateExactExecutables(targets, forceKillPaths: [switcherExe])
}

if action == "install", ProcessInfo.processInfo.environment["JULING_SKIP_REGISTER"] != "1" {
    refreshSystemInputMethodCaches()
    let lsregister = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister"
    if fm.isExecutableFile(atPath: lsregister) {
        for (flag, path) in [("-u", source.path), ("-f", target.path)] {
            let task = Process()
            task.executableURL = URL(fileURLWithPath: lsregister)
            task.arguments = [flag, path]
            try? task.run()
            task.waitUntilExit()
        }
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
    if exists { startInputMethod() }
}

/// v0.8.4 以前的設定視窗與本程式都掛在 JuLing.app 底下，系統會誤判輸入法還活著而不重啟，
/// 開著的程式就一直打不出字。必須用 -n 主動開新行程，系統才會通知它們重新連線。
func startInputMethod() {
    guard let resolved = realpath(target.path, nil) else { return }
    defer { free(resolved) }
    let executable = String(cString: resolved) + "/Contents/MacOS/JuLing"
    var pids = [pid_t](repeating: 0, count: 16384)
    let total = proc_listallpids(&pids, Int32(pids.count * MemoryLayout<pid_t>.stride))
    if pids.prefix(Int(max(total, 0))).contains(where: { $0 > 1 && $0 != keepPid && processPath($0) == executable }) {
        return
    }
    let task = Process()
    task.executableURL = URL(fileURLWithPath: "/usr/bin/open")
    task.arguments = ["-n", "-g", target.path]
    try? task.run()
    task.waitUntilExit()
}
