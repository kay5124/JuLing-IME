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
}

public enum JuLingSettingsTab: String, CaseIterable, Identifiable, Sendable {
    case general
    case candidates
    case library
    case diagnostics
    case about

    public var id: String { rawValue }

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
