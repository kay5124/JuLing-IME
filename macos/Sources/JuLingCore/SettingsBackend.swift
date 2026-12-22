import AppKit
import CJuLingFFI
import JuLingModels

private typealias ErrorPointer = UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>

private func checked(_ action: (ErrorPointer) -> Bool) throws {
    var error: UnsafeMutablePointer<CChar>?
    guard action(&error) else {
        throw JuLingBackendError(takeString(error) ?? "無法完成操作")
    }
}

public final class JuLingSettingsBackend: SettingsBackendProtocol {
    public let engineVersion = JuLingEngineClient.version
    public let appVersion: String
    public let dataDirectory: URL
    private let updates: UpdateService
    private let lock = NSLock()
    private var library: OpaquePointer?
    private var plans: [String: OpaquePointer] = [:]

    public init(dataDirectory: URL = JuLingPaths.defaultDataDirectory) {
        self.dataDirectory = dataDirectory
        appVersion = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String
            ?? JuLingEngineClient.version
        updates = UpdateService(current: appVersion)
    }

    deinit {
        plans.values.forEach { juling_import_plan_free($0) }
        juling_library_free(library)
    }

    public func loadPreferences() throws -> PreferencesSnapshot {
        var p = JuLingPrefs()
        try lock.withLock {
            try checked { juling_prefs_read(dataDirectory.path, &p, $0) }
        }
        return PreferencesSnapshot(
            simplified: p.simplified, fullWidth: p.full_width, autoSelect: p.auto_select,
            mixedInput: p.mixed_input, prediction: p.prediction, horizontal: p.horizontal,
            memoryEnabled: p.memory_enabled
        )
    }

    private func save(_ action: (String, ErrorPointer) -> Bool) throws {
        try lock.withLock { try checked { action(dataDirectory.path, $0) } }
        preferencesChanged()
    }

    public func saveSimplified(_ value: Bool) throws {
        try save { juling_prefs_save_simplified($0, value, $1) }
    }

    public func saveFullWidth(_ value: Bool) throws {
        try save { juling_prefs_save_full_width($0, value, $1) }
    }

    public func saveAutoSelect(_ value: Bool) throws {
        try save { juling_prefs_save_auto_select($0, value, $1) }
    }

    public func saveMixedInput(_ value: Bool) throws {
        try save { juling_prefs_save_mixed_input($0, value, $1) }
    }

    public func savePrediction(_ value: Bool) throws {
        try save { juling_prefs_save_prediction($0, value, $1) }
    }

    public func saveHorizontal(_ value: Bool) throws {
        try save { juling_prefs_save_horizontal($0, value, $1) }
    }

    public func saveMemoryEnabled(_ value: Bool) throws {
        try save { juling_prefs_save_memory($0, value, $1) }
    }

    public func clearMemory() throws {
        try save { juling_prefs_clear_memory($0, $1) }
    }

    private func withLibrary<T>(reload: Bool = false, changed: Bool = false,
                                _ action: (OpaquePointer) throws -> T) throws -> T {
        let result = try lock.withLock {
            if reload || library == nil {
                var error: UnsafeMutablePointer<CChar>?
                guard let new = juling_library_open(dataDirectory.path, &error) else {
                    throw JuLingBackendError(takeString(error) ?? "無法開啟話術庫")
                }
                juling_library_free(library)
                library = new
            }
            guard let library else { throw JuLingBackendError("話術庫尚未開啟") }
            return try action(library)
        }
        if changed { preferencesChanged() }
        return result
    }

    public func loadLibrary() throws -> LibrarySnapshot {
        try withLibrary(reload: true) { library in
            let entries = try (0..<juling_library_count(library)).map { index in
                var row = JuLingPhraseEntry()
                guard juling_library_entry_at(library, index, &row) else {
                    throw JuLingBackendError("話術索引無效")
                }
                defer { juling_phrase_entry_free(&row) }
                guard let code = row.code, let title = row.title, let text = row.text,
                      let category = row.category else { throw JuLingBackendError("話術內容無效") }
                return PhraseEntryModel(index: index, code: String(cString: code), title: String(cString: title),
                                        text: String(cString: text), category: String(cString: category),
                                        starred: row.starred)
            }
            guard let json = takeString(juling_library_categories_json(library)) else {
                throw JuLingBackendError("無法讀取分類")
            }
            return LibrarySnapshot(entries: entries, categories: try JSONDecoder().decode([String].self, from: Data(json.utf8)))
        }
    }

    public func suggestPhraseCode() throws -> String {
        try withLibrary {
            guard let code = takeString(juling_library_suggest_code($0)) else {
                throw JuLingBackendError("無法產生快捷代碼")
            }
            return code
        }
    }

    public func savePhrase(index: Int?, code: String, title: String, text: String,
                           category: String, starred: Bool) throws -> Int {
        guard (index ?? 0) >= 0, ![code, title, text, category].contains(where: { $0.utf8.contains(0) })
        else { throw JuLingBackendError("話術索引或內容無效") }
        return try withLibrary(changed: true) { library in
            var saved = 0
            try checked {
                juling_library_save(library, Int64(index ?? -1), code, title, text, category, starred, &saved, $0)
            }
            return saved
        }
    }

    public func deletePhrases(indices: [Int]) throws {
        try withLibrary(changed: true) { library in
            try checked { juling_library_delete_many(library, indices, indices.count, $0) }
        }
    }

    public func organizePhrases(indices: [Int], category: String?, starred: Bool?) throws {
        guard category?.utf8.contains(0) != true else { throw JuLingBackendError("分類無效") }
        try withLibrary(changed: true) { library in
            let mark: Int8 = starred.map { $0 ? 1 : 0 } ?? -1
            try checked { error in
                if let category {
                    return juling_library_organize(library, indices, indices.count, category, mark, error)
                }
                return juling_library_organize(library, indices, indices.count, nil, mark, error)
            }
        }
    }

    public func exportPhrases(to url: URL, indices: [Int]) throws -> Int {
        guard url.isFileURL else { throw JuLingBackendError("請選擇本機檔案") }
        return try withLibrary { library in
            var count = 0
            try checked { juling_library_export(library, url.path, indices, indices.count, &count, $0) }
            return count
        }
    }

    public func previewImportPhrases(from url: URL) throws -> ImportPreviewModel {
        guard url.isFileURL else { throw JuLingBackendError("請選擇本機檔案") }
        return try withLibrary { library in
            var added = 0, skipped = 0
            var error: UnsafeMutablePointer<CChar>?
            guard let plan = juling_library_preview_import(library, url.path, &added, &skipped, &error) else {
                throw JuLingBackendError(takeString(error) ?? "無法預覽匯入")
            }
            let token = UUID().uuidString
            plans[token] = plan
            return ImportPreviewModel(added: added, skipped: skipped, token: token)
        }
    }

    public func applyImport(token: String) throws {
        try withLibrary(changed: true) { library in
            guard let plan = plans.removeValue(forKey: token) else { throw JuLingBackendError("預覽已失效") }
            try checked { juling_library_apply_import(library, plan, $0) }
        }
    }

    public func cancelImport(token: String) {
        lock.withLock { juling_import_plan_free(plans.removeValue(forKey: token)) }
    }

    public func runDiagnostics() -> DiagnosticsReport {
        DiagnosticsService.report(directory: dataDirectory, appVersion: appVersion, engineVersion: engineVersion)
    }

    public func restartInputMethod() throws { try DiagnosticsService.restartInputMethod() }
    public func checkForUpdates() async -> UpdateCheckOutcome { await updates.check() }

    public func installDownloadedUpdate(_ dmgURL: URL) async throws {
        try await Task.detached(priority: .userInitiated) { [updates] in
            try updates.verifyAndInstallUpdate(at: dmgURL)
        }.value
    }

    public func relaunchInstalledApp(tab: JuLingSettingsTab) throws {
        try updates.relaunchInstalledApp(tab: tab)
    }

    public func openDownloadedUpdate(_ dmgURL: URL) {
        do { try updates.verifyAndOpenUpdate(at: dmgURL) }
        catch { DispatchQueue.main.async { NSAlert(error: error).runModal() } }
    }

    public func openInFinder(_ url: URL) {
        guard url.isFileURL else { return }
        NSWorkspace.shared.activateFileViewerSelecting([url])
    }
}
