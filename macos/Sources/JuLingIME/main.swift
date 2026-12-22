import Cocoa
import InputMethodKit
import JuLingCore
import JuLingModels

// macOS 只要看到任何行程掛在 JuLing.app 底下，就當作輸入法還活著而不重新啟動。
// 設定視窗必須在 NSApplication 建立前換成內嵌的獨立 App。
if JuLingSettingsTab.requested(by: CommandLine.arguments) != nil {
    let settings = JuLingPaths.settingsExecutable(in: Bundle.main.bundleURL).path
    var arguments = ([settings] + CommandLine.arguments.dropFirst()).map { strdup($0) }
    arguments.append(nil)
    execv(settings, &arguments)
    FileHandle.standardError.write(Data("無法開啟句翎設定：\(String(cString: strerror(errno)))\n".utf8))
    exit(1)
}

MainActor.assumeIsolated {
    let app = NSApplication.shared
    let server = IMKServer(name: JuLingPaths.connectionName,
                           bundleIdentifier: Bundle.main.bundleIdentifier ?? JuLingPaths.bundleIdentifier)
    withExtendedLifetime(server) { app.run() }
}
