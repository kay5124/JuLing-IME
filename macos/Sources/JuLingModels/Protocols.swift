import CoreGraphics
import Foundation

public struct JuLingBackendError: LocalizedError, Equatable, Sendable {
    public let message: String

    public init(_ message: String) {
        self.message = message
    }

    public var errorDescription: String? { message }
}

public struct PreferencesSnapshot: Equatable, Sendable {
    public var simplified: Bool
    public var fullWidth: Bool
    public var autoSelect: Bool
    public var mixedInput: Bool
    public var prediction: Bool
    public var horizontal: Bool
    public var memoryEnabled: Bool

    public init(
        simplified: Bool = false,
        fullWidth: Bool = true,
        autoSelect: Bool = true,
        mixedInput: Bool = true,
        prediction: Bool = true,
        horizontal: Bool = false,
        memoryEnabled: Bool = true
    ) {
        self.simplified = simplified
        self.fullWidth = fullWidth
        self.autoSelect = autoSelect
        self.mixedInput = mixedInput
        self.prediction = prediction
        self.horizontal = horizontal
        self.memoryEnabled = memoryEnabled
    }
}

public struct PhraseEntryModel: Equatable, Identifiable, Sendable {
    public var index: Int
    public var code: String
    public var title: String
    public var text: String
    public var category: String
    public var starred: Bool

    public var id: Int { index }
    public var isNeedsRepair: Bool { code.isEmpty }

    public init(
        index: Int,
        code: String,
        title: String,
        text: String,
        category: String = "",
        starred: Bool = false
    ) {
        self.index = index
        self.code = code
        self.title = title
        self.text = text
        self.category = category
        self.starred = starred
    }
}

public struct LibrarySnapshot: Equatable, Sendable {
    public var entries: [PhraseEntryModel]
    public var categories: [String]

    public init(entries: [PhraseEntryModel] = [], categories: [String] = []) {
        self.entries = entries
        self.categories = categories
    }
}

public struct ImportPreviewModel: Equatable, Sendable {
    public var added: Int
    public var skipped: Int
    public var token: String

    public init(added: Int, skipped: Int, token: String) {
        self.added = added
        self.skipped = skipped
        self.token = token
    }
}

public enum UpdateCheckOutcome: Equatable, Sendable {
    case upToDate(currentVersion: String)
    case updateAvailable(tag: String, downloadedDMGPath: URL)
    case deferred(message: String)
    case failed(message: String)
}

public struct DiagnosticFileStatus: Equatable, Identifiable, Sendable {
    public var name: String
    public var exists: Bool
    public var detail: String

    public var id: String { name }

    public init(name: String, exists: Bool, detail: String = "") {
        self.name = name
        self.exists = exists
        self.detail = detail
    }
}

public struct DiagnosticsReport: Equatable, Sendable {
    public var appVersion: String
    public var engineVersion: String
    public var installPath: String
    public var isInstalledInInputMethods: Bool
    public var dataDirectoryPath: String
    public var dataDirectoryWritable: Bool
    public var runningIMEProcesses: [String]
    public var fileStatuses: [DiagnosticFileStatus]
    public var summary: String

    public init(
        appVersion: String,
        engineVersion: String,
        installPath: String,
        isInstalledInInputMethods: Bool,
        dataDirectoryPath: String,
        dataDirectoryWritable: Bool,
        runningIMEProcesses: [String],
        fileStatuses: [DiagnosticFileStatus],
        summary: String
    ) {
        self.appVersion = appVersion
        self.engineVersion = engineVersion
        self.installPath = installPath
        self.isInstalledInInputMethods = isInstalledInInputMethods
        self.dataDirectoryPath = dataDirectoryPath
        self.dataDirectoryWritable = dataDirectoryWritable
        self.runningIMEProcesses = runningIMEProcesses
        self.fileStatuses = fileStatuses
        self.summary = summary
    }
}

@MainActor
public protocol CandidateWindowPresenting: AnyObject {
    var onSelectCandidate: ((Int) -> Void)? { get set }
    func show(viewModel: CandidateViewModel, anchorRect: CGRect)
    func hide()
}

public protocol SettingsBackendProtocol: AnyObject {
    var appVersion: String { get }
    var engineVersion: String { get }
    var dataDirectory: URL { get }

    func loadPreferences() throws -> PreferencesSnapshot
    func saveSimplified(_ value: Bool) throws
    func saveFullWidth(_ value: Bool) throws
    func saveAutoSelect(_ value: Bool) throws
    func saveMixedInput(_ value: Bool) throws
    func savePrediction(_ value: Bool) throws
    func saveHorizontal(_ value: Bool) throws
    func saveMemoryEnabled(_ value: Bool) throws
    func clearMemory() throws

    func loadLibrary() throws -> LibrarySnapshot
    func suggestPhraseCode() throws -> String
    func savePhrase(
        index: Int?,
        code: String,
        title: String,
        text: String,
        category: String,
        starred: Bool
    ) throws -> Int
    func deletePhrases(indices: [Int]) throws
    func organizePhrases(indices: [Int], category: String?, starred: Bool?) throws
    func exportPhrases(to url: URL, indices: [Int]) throws -> Int
    func previewImportPhrases(from url: URL) throws -> ImportPreviewModel
    func applyImport(token: String) throws
    func cancelImport(token: String)

    func runDiagnostics() -> DiagnosticsReport
    func checkForUpdates() async -> UpdateCheckOutcome
    func installDownloadedUpdate(_ dmgURL: URL) async throws
    func relaunchInstalledApp(tab: JuLingSettingsTab) throws
    func openInFinder(_ url: URL)
    func openDownloadedUpdate(_ dmgURL: URL)
    func restartInputMethod() throws
}

public extension SettingsBackendProtocol {
    func installDownloadedUpdate(_ dmgURL: URL) async throws {
        throw JuLingBackendError("目前版本不支援直接安裝更新")
    }

    func relaunchInstalledApp(tab: JuLingSettingsTab) throws {
        throw JuLingBackendError("無法重新啟動新版句翎設定")
    }
}
