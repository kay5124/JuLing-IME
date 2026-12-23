import Foundation

public enum JuLingPaths {
    public static let bundleIdentifier = "com.juling.inputmethod.JuLing"
    public static let inputModeIdentifier = "com.juling.inputmethod.JuLing.zh"
    public static let connectionName = "JuLing_1_Connection"
    public static let displayName = "句翎注音"
    public static let appBundleName = "JuLing.app"

    public static let preferencesChangedNotification = Notification.Name(
        "com.juling.ime.preferencesDidChange"
    )
    public static let openSettingsNotification = Notification.Name(
        "com.juling.ime.openSettings"
    )

    public static var defaultDataDirectory: URL {
        let appSupport = FileManager.default.urls(
            for: .applicationSupportDirectory,
            in: .userDomainMask
        ).first ?? URL(fileURLWithPath: NSHomeDirectory()).appendingPathComponent("Library/Application Support")
        return appSupport.appendingPathComponent("JuLingIME", isDirectory: true)
    }

    public static var userInputMethodsDirectory: URL {
        URL(fileURLWithPath: NSHomeDirectory())
            .appendingPathComponent("Library/Input Methods", isDirectory: true)
    }

    public static var installedAppBundleURL: URL {
        userInputMethodsDirectory.appendingPathComponent(appBundleName, isDirectory: true)
    }

    private static let settingsBundlePath = "Contents/Helpers/JuLingSettings.app"

    public static func executable(in app: URL) -> URL {
        app.appendingPathComponent("Contents/MacOS/JuLing")
    }

    /// 更新後仍在執行的舊版，自己的檔案可能已被刪除，開設定要改用正式安裝的那一份。
    public static func launchExecutable(installed: URL = installedAppBundleURL, running: URL?) -> URL? {
        let installed = executable(in: installed)
        return FileManager.default.isExecutableFile(atPath: installed.path) ? installed : running
    }

    public static func settingsExecutable(in app: URL) -> URL {
        app.appendingPathComponent(settingsBundlePath + "/Contents/MacOS/JuLingSettings")
    }

    public static func inputMethodBundle(containing bundle: URL) -> URL {
        let bundle = bundle.standardizedFileURL
        guard bundle.path.hasSuffix("/" + appBundleName + "/" + settingsBundlePath) else { return bundle }
        return bundle.deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
    }
}

public enum JuLingSettingsTab: String, CaseIterable, Identifiable, Sendable {
    case general
    case candidates
    case library
    case diagnostics
    case about

    public var id: String { rawValue }

    private static let launchArguments: [String: JuLingSettingsTab] = [
        "--settings": .general, "--phrases": .library, "--diagnostics": .diagnostics,
        "--about": .about, "--check-update": .about
    ]

    public static func requested(by arguments: [String]) -> JuLingSettingsTab? {
        arguments.dropFirst().compactMap { launchArguments[$0] }.first
    }

    public var title: String {
        switch self {
        case .general: return "一般"
        case .candidates: return "選字"
        case .library: return "話術庫"
        case .diagnostics: return "診斷"
        case .about: return "關於與更新"
        }
    }

    public var symbolName: String {
        switch self {
        case .general: return "slider.horizontal.3"
        case .candidates: return "text.cursor"
        case .library: return "text.book.closed"
        case .diagnostics: return "stethoscope"
        case .about: return "arrow.down.circle"
        }
    }
}
