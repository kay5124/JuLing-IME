import Foundation
@testable import JuLingModels
@testable import JuLingSettings

final class MockSettingsBackend: SettingsBackendProtocol {
    let appVersion = "0.7.10"
    let engineVersion = "0.7.10"
    let dataDirectory = URL(fileURLWithPath: "/tmp/juling-test", isDirectory: true)

    var preferences = PreferencesSnapshot()
    var entries: [PhraseEntryModel]
    var failure: JuLingBackendError?
    var preview = ImportPreviewModel(added: 3, skipped: 2, token: "token-1")
    var outcome = UpdateCheckOutcome.upToDate(currentVersion: "0.7.10")
    var installFailure: JuLingBackendError?
    var relaunchFailure: JuLingBackendError?
    var whileInstalling: (@MainActor () async -> Void)?
    var whileRelaunching: (() -> Void)?
    private(set) var calls: [String] = []

    init(entries: [PhraseEntryModel] = MockSettingsBackend.samples) {
        self.entries = entries
    }

    static let samples = [
        PhraseEntryModel(index: 0, code: "hi", title: "問候", text: "您好，很高興為您服務", category: "客服", starred: true),
        PhraseEntryModel(index: 1, code: "ship-late", title: "出貨延遲", text: "不好意思讓您久等了\n商品預計明天寄出", category: "物流"),
        PhraseEntryModel(index: 2, code: "", title: "", text: "壞掉的一行"),
        PhraseEntryModel(index: 3, code: "bye", title: "結尾", text: "謝謝您，祝您順心"),
        PhraseEntryModel(index: 4, code: "refund", title: "退款說明", text: "退款會在七個工作天內完成", category: "客服"),
    ]

    private func record(_ call: String) throws {
        calls.append(call)
        if let failure { throw failure }
    }

    func forgetCalls() { calls = [] }

    func loadPreferences() throws -> PreferencesSnapshot {
        if let failure { throw failure }
        return preferences
    }

    func saveSimplified(_ value: Bool) throws {
        try record("simplified=\(value)")
        preferences.simplified = value
    }
    func saveFullWidth(_ value: Bool) throws {
        try record("fullWidth=\(value)")
        preferences.fullWidth = value
    }
    func saveAutoSelect(_ value: Bool) throws {
        try record("autoSelect=\(value)")
        preferences.autoSelect = value
    }
    func saveMixedInput(_ value: Bool) throws {
        try record("mixedInput=\(value)")
        preferences.mixedInput = value
    }
    func savePrediction(_ value: Bool) throws {
        try record("prediction=\(value)")
        preferences.prediction = value
    }
    func saveHorizontal(_ value: Bool) throws {
        try record("horizontal=\(value)")
        preferences.horizontal = value
    }
    func saveMemoryEnabled(_ value: Bool) throws {
        try record("memoryEnabled=\(value)")
        preferences.memoryEnabled = value
    }
    func clearMemory() throws { try record("clearMemory") }

    func loadLibrary() throws -> LibrarySnapshot {
        if let failure { throw failure }
        let names = Set(entries.map(\.category)).subtracting([""])
        return LibrarySnapshot(entries: entries, categories: names.sorted())
    }

    func suggestPhraseCode() throws -> String { "qa" }

    func savePhrase(
        index: Int?, code: String, title: String, text: String, category: String, starred: Bool
    ) throws -> Int {
        try record("save \(index.map(String.init) ?? "new") \(code)")
        let position = index ?? entries.count
        let entry = PhraseEntryModel(
            index: position, code: code.isEmpty ? "auto" : code, title: title, text: text,
            category: category, starred: starred
        )
        if index == nil { entries.append(entry) } else { entries[position] = entry }
        return position
    }

    func deletePhrases(indices: [Int]) throws {
        try record("delete \(indices)")
        entries.removeAll { indices.contains($0.index) }
        for position in entries.indices { entries[position].index = position }
    }

    func organizePhrases(indices: [Int], category: String?, starred: Bool?) throws {
        try record(
            "organize \(indices) \(category.map { "[\($0)]" } ?? "-") \(starred.map(String.init) ?? "-")"
        )
        for index in indices {
            if let category { entries[index].category = category }
            if let starred { entries[index].starred = starred }
        }
    }

    func exportPhrases(to url: URL, indices: [Int]) throws -> Int {
        try record("export \(url.lastPathComponent) \(indices)")
        try Data("匯出".utf8).write(to: url, options: .withoutOverwriting)
        return indices.count
    }

    func previewImportPhrases(from url: URL) throws -> ImportPreviewModel {
        try record("preview \(url.lastPathComponent)")
        return preview
    }
    func applyImport(token: String) throws {
        try record("apply \(token)")
        entries.append(PhraseEntryModel(index: entries.count, code: "new", title: "匯入", text: "匯入的內容"))
    }
    func cancelImport(token: String) { calls.append("cancel \(token)") }

    func runDiagnostics() -> DiagnosticsReport {
        calls.append("diagnostics")
        return DiagnosticsReport(
            appVersion: appVersion, engineVersion: engineVersion,
            installPath: "/Users/tester/Library/Input Methods/JuLing.app",
            isInstalledInInputMethods: true,
            dataDirectoryPath: "/Users/tester/Library/Application Support/JuLingIME",
            dataDirectoryWritable: true,
            runningIMEProcesses: ["JuLing（pid 4321）"],
            fileStatuses: [
                DiagnosticFileStatus(name: "phrases.txt", exists: true, detail: "5 則，1 則待修正"),
                DiagnosticFileStatus(name: "mode.txt", exists: true),
                DiagnosticFileStatus(name: "selection-memory.txt", exists: false),
            ],
            summary: "輸入法運作正常。"
        )
    }
    func checkForUpdates() async -> UpdateCheckOutcome {
        calls.append("checkForUpdates")
        return outcome
    }
    func installDownloadedUpdate(_ dmgURL: URL) async throws {
        calls.append("install \(dmgURL.lastPathComponent)")
        await whileInstalling?()
        if let installFailure { throw installFailure }
    }
    func relaunchInstalledApp(tab: JuLingSettingsTab) throws {
        calls.append("relaunch \(tab.rawValue)")
        whileRelaunching?()
        if let relaunchFailure { throw relaunchFailure }
    }
    func openInFinder(_ url: URL) { calls.append("finder \(url.path)") }
    func openDownloadedUpdate(_ dmgURL: URL) { calls.append("open \(dmgURL.lastPathComponent)") }
    func restartInputMethod() throws { try record("restart") }
}

@MainActor
final class MockFileDialogs: FileDialogs {
    var importURL: URL?
    var exportURL: URL?
    private(set) var suggestedName: String?

    func chooseImportFile() async -> URL? { importURL }
    func chooseExportDestination(suggestedName: String) async -> URL? {
        self.suggestedName = suggestedName
        return exportURL
    }
}
