import Combine
import Foundation
import JuLingModels

enum LibraryFilter: Hashable {
    case all, starred, needsRepair, uncategorized
    case category(String)

    var name: String {
        switch self {
        case .all: return "全部話術"
        case .starred: return "星號"
        case .needsRepair: return "待修正"
        case .uncategorized: return "未分類"
        case .category(let name): return name
        }
    }

    /// 待修正的話術還不能分類，所以不混進「未分類」。
    func accepts(_ entry: PhraseEntryModel) -> Bool {
        switch self {
        case .all: return true
        case .starred: return entry.starred
        case .needsRepair: return entry.isNeedsRepair
        case .uncategorized: return entry.category.isEmpty && !entry.isNeedsRepair
        case .category(let name): return entry.category == name
        }
    }
}

struct PhraseDraft: Equatable {
    /// 空值代表還沒存過的新話術。
    var index: Int?
    var title = ""
    var code = ""
    var text = ""
    var category = ""
    var starred = false
}

enum PhraseField: Hashable {
    case title, code, category, text
}

struct ExportPlan: Equatable {
    /// 永遠不是空的；引擎會把空清單當成「全部」。
    var indices: [Int]
    var needsRepair: Int
    var isSelection: Bool
    /// 沒有勾選時，會一起匯出但目前清單沒顯示的筆數。
    var hidden: Int
}

/// 會離開目前編輯內容的動作；有未儲存的修改時要先問過。
enum LeavingAction: Equatable {
    case open(Int)
    case create
    case duplicate
    case check(Set<Int>)
    case closeWindow
    case installUpdate
}

enum LibraryPrompt: Equatable {
    case unsaved(LeavingAction)
    case deleteCurrent
    case deleteChecked
    case export(ExportPlan)
}

@MainActor
final class LibraryViewModel: ObservableObject {
    static let categoryLimit = 16
    static let exportFileName = "句翎話術.txt"
    static let uncategorizedName = "未分類"
    /// 與 `native/engine/src/library/groups.rs` 的保留名稱一致。
    static let reservedCategories: Set<String> = ["全部", "星號", "常用", "待修正"]

    @Published private(set) var entries: [PhraseEntryModel] = []
    @Published private(set) var categories: [String] = []
    @Published private(set) var loadError: String?
    @Published private(set) var checked: Set<Int> = []
    @Published private(set) var fieldErrors: [PhraseField: String] = [:]
    @Published private(set) var importPreview: ImportPreviewModel?
    @Published var notice: Notice?
    @Published var prompt: LibraryPrompt?
    @Published var batchCategory = ""
    @Published var draft = PhraseDraft() {
        didSet { if draft != oldValue { clearFixedErrors(oldValue) } }
    }
    @Published var searchText = "" {
        didSet { if searchText != oldValue { conditionsChanged() } }
    }
    @Published var filter: LibraryFilter = .all {
        didSet { if filter != oldValue { conditionsChanged() } }
    }

    /// 使用者同意關閉後才呼叫。
    var onCloseConfirmed: (() -> Void)?
    /// 使用者處理完未存話術後回到關於頁續裝更新。
    var onInstallUpdateConfirmed: (() -> Void)?

    private let backend: any SettingsBackendProtocol
    private let dialogs: any FileDialogs
    private var baseline = PhraseDraft()

    init(backend: any SettingsBackendProtocol, dialogs: any FileDialogs) {
        self.backend = backend
        self.dialogs = dialogs
        load()
    }

    // MARK: 清單

    var visibleEntries: [PhraseEntryModel] {
        let query = searchText.trimmingCharacters(in: .whitespacesAndNewlines)
        return entries.filter { filter.accepts($0) && Self.matches($0, query) }
    }

    var needsRepairCount: Int { entries.filter(\.isNeedsRepair).count }
    var isDirty: Bool { draft != baseline }
    var isNew: Bool { draft.index == nil }
    var isRepairing: Bool { current?.isNeedsRepair ?? false }
    var isBatch: Bool { !checked.isEmpty }
    var isAllChecked: Bool { isBatch && checked == Set(visibleEntries.map(\.index)) }
    var filters: [LibraryFilter] {
        [.all, .starred] + (needsRepairCount > 0 ? [.needsRepair] : [])
            + categories.map(LibraryFilter.category) + [.uncategorized]
    }

    func count(_ filter: LibraryFilter) -> Int { entries.filter(filter.accepts).count }

    private var current: PhraseEntryModel? {
        draft.index.flatMap { index in entries.first { $0.index == index } }
    }

    private static func matches(_ entry: PhraseEntryModel, _ query: String) -> Bool {
        guard !query.isEmpty else { return true }
        let texts = [entry.code, entry.title, entry.text, entry.isNeedsRepair ? "待修正" : ""]
        return texts.contains { $0.localizedCaseInsensitiveContains(query) }
    }

    /// 第一次開啟時先帶使用者看待修正的那一則。
    func load() {
        guard fetch() else { return }
        checked = []
        if let first = entries.first(where: \.isNeedsRepair) ?? entries.first {
            open(first.index)
        } else {
            startDraft()
        }
    }

    private func fetch() -> Bool {
        do {
            let snapshot = try backend.loadLibrary()
            entries = snapshot.entries
            categories = snapshot.categories
            loadError = nil
        } catch {
            loadError = error.localizedDescription
            return false
        }
        if !filters.contains(filter) { filter = .all }
        checked.formIntersection(visibleEntries.map(\.index))
        return true
    }

    private func conditionsChanged() {
        let kept = checked.intersection(visibleEntries.map(\.index))
        let lost = checked.count - kept.count
        checked = kept
        notice = lost > 0 ? .info("\(lost) 則看不到了，已取消勾選。") : nil
    }

    func showAll() {
        searchText = ""
        filter = .all
    }

    func showNeedsRepair() {
        searchText = ""
        filter = .needsRepair
        if let first = visibleEntries.first, !isRepairing { select(first.index) }
    }

    // MARK: 離開目前內容

    private func leave(_ action: LeavingAction) {
        if isDirty {
            prompt = .unsaved(action)
        } else {
            perform(action)
        }
    }

    func saveThenContinue(_ action: LeavingAction) {
        prompt = nil
        if save() { perform(action) }
    }

    func discardThenContinue(_ action: LeavingAction) {
        prompt = nil
        revert()
        perform(action)
    }

    private func perform(_ action: LeavingAction) {
        notice = nil
        switch action {
        case .open(let index):
            checked = []
            open(index)
        case .create:
            checked = []
            startDraft()
        case .duplicate:
            startDraft(copying: current)
        case .check(let indices):
            if checked.isEmpty { batchCategory = "" }
            checked = indices
        case .closeWindow:
            onCloseConfirmed?()
        case .installUpdate:
            onInstallUpdateConfirmed?()
        }
    }

    /// 可以直接關閉時回傳 `true`；否則先問使用者。
    func canCloseNow() -> Bool {
        if isDirty { prompt = .unsaved(.closeWindow) }
        return !isDirty
    }

    /// 安裝更新前確認未儲存的話術；確認後回到更新頁續裝，不關視窗。
    func canInstallUpdateNow() -> Bool {
        if isDirty { prompt = .unsaved(.installUpdate) }
        return !isDirty
    }

    // MARK: 單筆編輯

    func select(_ index: Int) {
        if draft.index == index, !isBatch { return }
        leave(.open(index))
    }

    func moveSelection(_ offset: Int) {
        let visible = visibleEntries
        guard !visible.isEmpty else { return }
        let position = visible.firstIndex { $0.index == draft.index }
        let next = position.map { min(max($0 + offset, 0), visible.count - 1) } ?? 0
        select(visible[next].index)
    }

    func create() { leave(.create) }
    func duplicate() { leave(.duplicate) }

    func revert() {
        draft = baseline
        fieldErrors = [:]
        notice = nil
        if isNew, let first = visibleEntries.first ?? entries.first { open(first.index) }
    }

    func suggestCode() {
        do {
            draft.code = try backend.suggestPhraseCode()
        } catch {
            notice = .failure("沒有取得建議代碼。\n\(error.localizedDescription)")
        }
    }

    private func open(_ index: Int) {
        guard let entry = entries.first(where: { $0.index == index }) else { return }
        replaceDraft(PhraseDraft(
            index: index,
            title: entry.title,
            code: entry.isNeedsRepair ? suggestedCode() : entry.code,
            text: entry.text,
            category: entry.category,
            starred: entry.starred
        ))
    }

    /// 在某個分類裡按新增，就直接放進那個分類。
    private func startDraft(copying source: PhraseEntryModel? = nil) {
        var blank = PhraseDraft(code: suggestedCode())
        if let source {
            blank.category = source.category
        } else if case .category(let name) = filter {
            blank.category = name
        } else if filter == .starred {
            blank.starred = true
        }
        replaceDraft(blank)
        if let source {
            draft.title = source.title
            draft.text = source.text
            notice = .info("已複製成新話術，改好後按「儲存」。")
        }
    }

    private func replaceDraft(_ value: PhraseDraft) {
        baseline = value
        draft = value
        fieldErrors = [:]
    }

    /// 取不到建議時留空，儲存時會由系統自動填寫。
    private func suggestedCode() -> String { (try? backend.suggestPhraseCode()) ?? "" }

    @discardableResult
    func save() -> Bool {
        fieldErrors = problems(in: draft)
        guard fieldErrors.isEmpty else {
            notice = .failure("還有欄位要修改，請看紅色的說明。")
            return false
        }
        let saved: Int
        do {
            saved = try backend.savePhrase(
                index: draft.index,
                code: Self.normalizedCode(draft.code),
                title: draft.title.trimmingCharacters(in: .whitespacesAndNewlines),
                text: draft.text,
                category: Self.normalizedCategory(draft.category),
                starred: draft.starred
            )
        } catch {
            notice = .failure("沒有儲存成功，你輸入的內容還在。\n\(error.localizedDescription)")
            return false
        }
        baseline = draft
        guard fetch() else { return true }
        if !visibleEntries.contains(where: { $0.index == saved }) { showAll() }
        open(saved)
        notice = .success("已儲存。")
        return true
    }

    func requestDelete() {
        if !isNew { prompt = .deleteCurrent }
    }

    func confirmDelete() {
        prompt = nil
        guard let index = draft.index else { return }
        delete([index])
    }

    private func delete(_ indices: [Int]) {
        do {
            try backend.deletePhrases(indices: indices)
        } catch {
            notice = .failure("沒有刪除成功，話術都還在。\n\(error.localizedDescription)")
            return
        }
        let anchor = draft.index ?? 0
        let next = anchor - indices.filter { $0 < anchor }.count
        checked = []
        guard fetch() else { return }
        let visible = visibleEntries
        if let entry = visible.first(where: { $0.index >= next }) ?? visible.last ?? entries.first {
            open(entry.index)
        } else {
            startDraft()
        }
        notice = .success("已刪除 \(indices.count) 則。")
    }

    // MARK: 欄位檢查

    private func problems(in draft: PhraseDraft) -> [PhraseField: String] {
        var problems: [PhraseField: String] = [:]
        if draft.title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            problems[.title] = "請填標題，例如「問候」。"
        } else if draft.title.contains("|") {
            problems[.title] = "標題不能有直線，請改用全形「｜」。"
        }
        if draft.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            problems[.text] = "請填回覆內容。"
        }
        let code = Self.normalizedCode(draft.code)
        if !code.utf8.allSatisfy({ (97...122).contains($0) || $0 == 95 || $0 == 45 }) {
            problems[.code] = "只能用英文字母、底線或連字號，也可以留空。"
        } else if !code.isEmpty, entries.contains(where: { $0.code == code && $0.index != draft.index }) {
            problems[.code] = "這個代碼用過了，請換一個或留空。"
        }
        if let problem = Self.categoryProblem(draft.category) { problems[.category] = problem }
        return problems
    }

    static func categoryProblem(_ category: String) -> String? {
        let name = normalizedCategory(category)
        if name.unicodeScalars.count > categoryLimit { return "分類名稱最多 \(categoryLimit) 個字。" }
        if reservedCategories.contains(name) { return "「\(name)」是句翎使用的名稱，請換一個。" }
        return nil
    }

    private static func normalizedCode(_ code: String) -> String {
        code.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
    }

    private static func normalizedCategory(_ category: String) -> String {
        let name = category.trimmingCharacters(in: .whitespacesAndNewlines)
        return name == uncategorizedName ? "" : name
    }

    private func clearFixedErrors(_ old: PhraseDraft) {
        guard !fieldErrors.isEmpty else { return }
        if draft.title != old.title { fieldErrors[.title] = nil }
        if draft.code != old.code { fieldErrors[.code] = nil }
        if draft.category != old.category { fieldErrors[.category] = nil }
        if draft.text != old.text { fieldErrors[.text] = nil }
    }

    // MARK: 勾選與批次整理

    func toggleCheck(_ index: Int) {
        updateChecked(checked.symmetricDifference([index]))
    }

    func toggleCheckAll() {
        updateChecked(isAllChecked ? [] : Set(visibleEntries.map(\.index)))
    }

    func uncheckAll() { updateChecked([]) }

    private func updateChecked(_ indices: Set<Int>) {
        // 勾選會把右邊換成整理畫面，所以先處理沒存的內容。
        if checked.isEmpty {
            leave(.check(indices))
        } else {
            checked = indices
            notice = nil
        }
    }

    func moveChecked() {
        let name = Self.normalizedCategory(batchCategory)
        if batchCategory.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            notice = .info("請先選一個分類，或輸入新的分類名稱。")
        } else if let problem = Self.categoryProblem(batchCategory) {
            notice = .failure(problem)
        } else {
            organize(category: name, starred: nil, done: name.isEmpty ? "移回未分類" : "移到「\(name)」")
        }
    }

    func uncategorizeChecked() { organize(category: "", starred: nil, done: "移回未分類") }

    func starChecked(_ starred: Bool) {
        organize(category: nil, starred: starred, done: starred ? "加上星號" : "取消星號")
    }

    private func organize(category: String?, starred: Bool?, done: String) {
        let pending = entries.filter { checked.contains($0.index) && $0.isNeedsRepair }.count
        guard pending == 0 else {
            notice = .info("勾選的有 \(pending) 則「待修正」，修好才能分類或標星號。請先取消勾選這幾則。")
            return
        }
        let indices = checked.sorted()
        do {
            try backend.organizePhrases(indices: indices, category: category, starred: starred)
        } catch {
            notice = .failure("沒有整理成功，話術和勾選都還在。\n\(error.localizedDescription)")
            return
        }
        checked = []
        guard fetch() else { return }
        if let index = draft.index { open(index) }
        notice = .success("已將 \(indices.count) 則\(done)。")
    }

    func requestDeleteChecked() {
        if isBatch { prompt = .deleteChecked }
    }

    func confirmDeleteChecked() {
        prompt = nil
        if isBatch { delete(checked.sorted()) }
    }

    // MARK: 匯入

    func chooseImport() async {
        guard let url = await dialogs.chooseImportFile() else { return }
        do {
            let preview = try backend.previewImportPhrases(from: url)
            if preview.added == 0 {
                backend.cancelImport(token: preview.token)
                notice = .info("沒有新的話術可以加入，\(preview.skipped) 則都是重複的。原有話術不會被改掉。")
            } else {
                notice = nil
                importPreview = preview
            }
        } catch {
            notice = .failure("沒有匯入成功，原有話術不會被改掉。\n\(error.localizedDescription)")
        }
    }

    func confirmImport() {
        guard let preview = importPreview else { return }
        importPreview = nil
        do {
            try backend.applyImport(token: preview.token)
        } catch {
            notice = .failure("沒有匯入成功，原有話術不會被改掉。\n\(error.localizedDescription)")
            return
        }
        guard fetch() else { return }
        if !isDirty, isNew, let first = entries.first { open(first.index) }
        notice = .success("已新增 \(preview.added) 則，略過重複 \(preview.skipped) 則。")
    }

    func cancelImport() {
        guard let preview = importPreview else { return }
        importPreview = nil
        backend.cancelImport(token: preview.token)
    }

    // MARK: 匯出

    func requestExport() {
        let chosen = isBatch ? entries.filter { checked.contains($0.index) } : entries
        let valid = chosen.filter { !$0.isNeedsRepair }.map(\.index)
        if chosen.isEmpty {
            notice = .info("還沒有已儲存的話術可以匯出。")
        } else if valid.isEmpty {
            notice = .info("\(isBatch ? "勾選的" : "")話術都是「待修正」，修好並儲存後才能匯出。")
        } else {
            let visible = Set(visibleEntries.map(\.index))
            prompt = .export(ExportPlan(
                indices: valid,
                needsRepair: chosen.count - valid.count,
                isSelection: isBatch,
                hidden: isBatch ? 0 : valid.filter { !visible.contains($0) }.count
            ))
        }
    }

    func confirmExport(_ plan: ExportPlan) async {
        prompt = nil
        guard let chosen = await dialogs.chooseExportDestination(suggestedName: Self.exportFileName) else {
            return
        }
        do {
            let count = try export(plan.indices, to: chosen)
            notice = .success("已匯出 \(count) 則。")
        } catch {
            notice = .failure("沒有匯出成功，你的話術沒有變動。\n\(error.localizedDescription)")
        }
    }

    /// 引擎不覆寫既有檔案；使用者已在存檔視窗同意取代時，先寫到暫存位置再整份換上。
    private func export(_ indices: [Int], to url: URL) throws -> Int {
        guard url.pathExtension.lowercased() == "txt" else {
            return try backend.exportPhrases(to: url.appendingPathExtension("txt"), indices: indices)
        }
        let files = FileManager.default
        guard files.fileExists(atPath: url.path) else {
            return try backend.exportPhrases(to: url, indices: indices)
        }
        let directory = try files.url(
            for: .itemReplacementDirectory, in: .userDomainMask, appropriateFor: url, create: true
        )
        defer { try? files.removeItem(at: directory) }
        let staged = directory.appendingPathComponent(Self.exportFileName)
        let count = try backend.exportPhrases(to: staged, indices: indices)
        _ = try files.replaceItemAt(url, withItemAt: staged)
        return count
    }

    // MARK: 確認文字

    func title(for prompt: LibraryPrompt) -> String {
        switch prompt {
        case .unsaved: return "\(draftName)還沒儲存，要先儲存嗎？"
        case .deleteCurrent: return "要刪除\(draftName)嗎？"
        case .deleteChecked: return "要刪除勾選的 \(checked.count) 則話術嗎？"
        case .export(let plan):
            return plan.isSelection
                ? "要匯出勾選的 \(plan.indices.count) 則話術嗎？"
                : "要匯出全部 \(plan.indices.count) 則話術嗎？"
        }
    }

    func message(for prompt: LibraryPrompt) -> String {
        switch prompt {
        case .unsaved:
            return "不儲存的話，剛才輸入的內容會消失。"
        case .deleteCurrent:
            return "刪除前會自動備份。"
        case .deleteChecked:
            let names = entries.filter { checked.contains($0.index) }.prefix(2)
                .map { $0.title.isEmpty ? "「待修正的話術」" : "「\(Self.clip($0.title, 12))」" }
                .joined()
            let more = checked.count > 2 ? "等共 \(checked.count) 則" : ""
            return "會刪除\(names)\(more)。刪除前會自動備份。"
        case .export(let plan):
            var lines = ["會包含分類，不含星號。"]
            if plan.hidden > 0 { lines.append("其中 \(plan.hidden) 則目前沒有顯示在左邊清單。") }
            if plan.needsRepair > 0 { lines.append("\(plan.needsRepair) 則「待修正」不會匯出。") }
            if isDirty { lines.append("還沒儲存的內容不會匯出。") }
            return lines.joined(separator: "\n")
        }
    }

    private var draftName: String {
        let title = draft.title.trimmingCharacters(in: .whitespacesAndNewlines)
        return title.isEmpty ? "這則話術" : "「\(Self.clip(title, 18))」"
    }

    private static func clip(_ text: String, _ limit: Int) -> String {
        text.count > limit ? text.prefix(limit) + "…" : text
    }
}
