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
        case finished(UpdateCheckOutcome)
    }

    @Published private(set) var state: State = .idle

    let appVersion: String
    let engineVersion: String
    private let backend: any SettingsBackendProtocol

    init(backend: any SettingsBackendProtocol) {
        self.backend = backend
        appVersion = backend.appVersion
        engineVersion = backend.engineVersion
    }

    func check() async {
        guard state != .checking else { return }
        state = .checking
        state = .finished(await backend.checkForUpdates())
    }

    func openDownloadedUpdate() {
        guard case .finished(.updateAvailable(_, let dmg)) = state else { return }
        backend.openDownloadedUpdate(dmg)
    }
}
