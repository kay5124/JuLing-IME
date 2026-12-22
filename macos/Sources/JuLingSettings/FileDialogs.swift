import AppKit
import UniformTypeIdentifiers

@MainActor
protocol FileDialogs: AnyObject {
    func chooseImportFile() async -> URL?
    func chooseExportDestination(suggestedName: String) async -> URL?
}

@MainActor
final class PanelFileDialogs: FileDialogs {
    weak var window: NSWindow?

    func chooseImportFile() async -> URL? {
        let panel = NSOpenPanel()
        panel.message = "選擇要匯入的話術檔"
        panel.prompt = "選擇"
        panel.allowedContentTypes = [.plainText]
        panel.allowsMultipleSelection = false
        panel.canChooseDirectories = false
        return await present(panel)
    }

    func chooseExportDestination(suggestedName: String) async -> URL? {
        let panel = NSSavePanel()
        panel.message = "選擇話術檔要存在哪裡"
        panel.prompt = "匯出"
        panel.nameFieldStringValue = suggestedName
        panel.allowedContentTypes = [.plainText]
        panel.canCreateDirectories = true
        return await present(panel)
    }

    private func present(_ panel: NSSavePanel) async -> URL? {
        let response: NSApplication.ModalResponse
        if let window {
            response = await panel.beginSheetModal(for: window)
        } else {
            response = panel.runModal()
        }
        return response == .OK ? panel.url : nil
    }
}
