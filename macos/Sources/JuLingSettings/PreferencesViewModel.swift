import Combine
import Foundation
import JuLingModels

enum PreferenceOption: CaseIterable, Identifiable {
    case simplified, fullWidth, mixedInput, prediction, horizontal
    case autoSelect, memoryEnabled

    static let general: [PreferenceOption] = [
        .simplified, .fullWidth, .mixedInput, .prediction, .horizontal,
    ]
    static let candidates: [PreferenceOption] = [.autoSelect, .memoryEnabled]

    var id: Self { self }

    var title: String {
        switch self {
        case .simplified: return "輸出簡體字"
        case .fullWidth: return "全形標點"
        case .mixedInput: return "中英混打"
        case .prediction: return "即時預測"
        case .horizontal: return "橫排候選字"
        case .autoSelect: return "自動選字"
        case .memoryEnabled: return "記住我選過的字"
        }
    }

    var hint: String {
        switch self {
        case .simplified: return "選字時仍顯示繁體，填進輸入框時才轉成簡體。"
        case .fullWidth: return "預設開啟，中文輸入打出全形 ，。！？；關閉改為半形 , . ! ?，也可用 ⇧空白鍵 隨時切換。"
        case .mixedInput: return "組字途中按一下 Shift，就能在同一句裡接著打英文。"
        case .prediction: return "打字時先列出可能的下一個詞，按 Tab 或 ↑ 才會採用。"
        case .horizontal: return "候選字改成由左往右排列；話術清單固定直排。"
        case .autoSelect: return "依前後文挑比較合適的字，你自己選過的字優先。關閉後只看哪個詞比較常用。"
        case .memoryEnabled: return "你改選過的字下次會排在前面。紀錄只存在這台 Mac。"
        }
    }

    var keyPath: WritableKeyPath<PreferencesSnapshot, Bool> {
        switch self {
        case .simplified: return \.simplified
        case .fullWidth: return \.fullWidth
        case .mixedInput: return \.mixedInput
        case .prediction: return \.prediction
        case .horizontal: return \.horizontal
        case .autoSelect: return \.autoSelect
        case .memoryEnabled: return \.memoryEnabled
        }
    }

    func save(_ value: Bool, to backend: any SettingsBackendProtocol) throws {
        switch self {
        case .simplified: try backend.saveSimplified(value)
        case .fullWidth: try backend.saveFullWidth(value)
        case .mixedInput: try backend.saveMixedInput(value)
        case .prediction: try backend.savePrediction(value)
        case .horizontal: try backend.saveHorizontal(value)
        case .autoSelect: try backend.saveAutoSelect(value)
        case .memoryEnabled: try backend.saveMemoryEnabled(value)
        }
    }
}

@MainActor
final class PreferencesViewModel: ObservableObject {
    @Published private(set) var snapshot = PreferencesSnapshot()
    @Published private(set) var loadError: String?
    @Published private(set) var generalNotice: Notice?
    @Published private(set) var candidatesNotice: Notice?
    @Published var isConfirmingClear = false

    private let backend: any SettingsBackendProtocol

    init(backend: any SettingsBackendProtocol) {
        self.backend = backend
        reload()
    }

    /// 快捷鍵也能改設定，所以視窗每次回到前景都重讀一次。
    func reload() {
        do {
            let loaded = try backend.loadPreferences()
            if loaded != snapshot {
                snapshot = loaded
                generalNotice = nil
                candidatesNotice = nil
            }
            loadError = nil
        } catch {
            loadError = error.localizedDescription
        }
    }

    func value(_ option: PreferenceOption) -> Bool { snapshot[keyPath: option.keyPath] }

    func set(_ option: PreferenceOption, _ value: Bool) {
        let previous = snapshot[keyPath: option.keyPath]
        guard loadError == nil, value != previous else { return }
        snapshot[keyPath: option.keyPath] = value
        do {
            try option.save(value, to: backend)
            show(.success("已儲存，回到打字的視窗就會套用。"), for: option)
        } catch {
            snapshot[keyPath: option.keyPath] = previous
            show(
                .failure("「\(option.title)」沒有儲存成功，已改回原本的設定。\n\(error.localizedDescription)"),
                for: option
            )
        }
    }

    func requestClearMemory() { isConfirmingClear = true }

    func confirmClearMemory() {
        isConfirmingClear = false
        do {
            try backend.clearMemory()
            candidatesNotice = .success("已清除選字記憶。")
        } catch {
            candidatesNotice = .failure("沒有清除成功，選字記憶還在。\n\(error.localizedDescription)")
        }
    }

    private func show(_ notice: Notice, for option: PreferenceOption) {
        if PreferenceOption.general.contains(option) {
            generalNotice = notice
        } else {
            candidatesNotice = notice
        }
    }
}
