import Combine
import Foundation
import JuLingModels

@MainActor
final class DiagnosticsViewModel: ObservableObject {
    @Published private(set) var report: DiagnosticsReport?
    @Published private(set) var notice: Notice?

    private let backend: any SettingsBackendProtocol

    init(backend: any SettingsBackendProtocol) {
        self.backend = backend
    }

    func loadIfNeeded() {
        if report == nil { report = backend.runDiagnostics() }
    }

    func refresh() {
        report = backend.runDiagnostics()
        notice = .success("已重新檢查。")
    }

    func showDataFolder() { backend.openInFinder(backend.dataDirectory) }

    func restartInputMethod() {
        do {
            try backend.restartInputMethod()
            report = backend.runDiagnostics()
            notice = .success("已重新啟動輸入法，回到打字的視窗就能繼續使用。")
        } catch {
            notice = .failure("沒有重新啟動成功。\n\(error.localizedDescription)")
        }
    }
}

@MainActor
final class UpdateViewModel: ObservableObject {
    enum State: Equatable {
        case idle
        case checking
        case installing(tag: String)
        case finished(UpdateCheckOutcome)
    }

    @Published private(set) var state: State = .idle
    /// 失敗不是發生在檢查階段時，用來取代預設標題。
    @Published private(set) var failureTitle: String?

    var confirmBeforeInstall: () -> Bool = { true }
    var onInstalled: () throws -> Void = {}

    var isInstalling: Bool {
        if case .installing = state { return true }
        return false
    }

    let appVersion: String
    let engineVersion: String
    private let backend: any SettingsBackendProtocol

    init(backend: any SettingsBackendProtocol) {
        self.backend = backend
        appVersion = backend.appVersion
        engineVersion = backend.engineVersion
    }

    func check() async {
        guard state != .checking, !isInstalling else { return }
        failureTitle = nil
        state = .checking
        state = .finished(await backend.checkForUpdates())
    }

    func installDownloadedUpdate() async {
        guard case .finished(.updateAvailable(let tag, let dmg)) = state else { return }
        guard confirmBeforeInstall() else { return }
        state = .installing(tag: tag)
        do {
            try await backend.installDownloadedUpdate(dmg)
        } catch {
            fail("沒有安裝成功", error.localizedDescription)
            return
        }
        do {
            try onInstalled()
        } catch {
            fail("已安裝，但沒有重新開啟", "請關閉這個視窗後重新開啟設定。\n\(error.localizedDescription)")
        }
    }

    private func fail(_ title: String, _ message: String) {
        failureTitle = title
        state = .finished(.failed(message: message))
    }
}
