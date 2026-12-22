import Combine
import JuLingModels
import SwiftUI

@MainActor
final class SettingsModel: ObservableObject {
    @Published var tab: JuLingSettingsTab {
        // 安裝完成會直接重開，途中改的話術會遺失，所以停在關於頁。
        didSet { if update.isInstalling, tab != .about { tab = .about } }
    }

    let preferences: PreferencesViewModel
    let library: LibraryViewModel
    let diagnostics: DiagnosticsViewModel
    let update: UpdateViewModel

    init(
        backend: any SettingsBackendProtocol, dialogs: any FileDialogs, initialTab: JuLingSettingsTab
    ) {
        tab = initialTab
        preferences = PreferencesViewModel(backend: backend)
        library = LibraryViewModel(backend: backend, dialogs: dialogs)
        diagnostics = DiagnosticsViewModel(backend: backend)
        update = UpdateViewModel(backend: backend)
    }

    func moveTab(_ offset: Int) {
        let tabs = JuLingSettingsTab.allCases
        let position = tabs.firstIndex(of: tab) ?? 0
        tab = tabs[min(max(position + offset, 0), tabs.count - 1)]
    }
}

struct SettingsRootView: View {
    @ObservedObject var model: SettingsModel

    var body: some View {
        HStack(spacing: 0) {
            SettingsSidebar(model: model, library: model.library).frame(width: 176)
            Rectangle().fill(Theme.border).frame(width: 1).ignoresSafeArea()
            page.frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        .background(Theme.back.ignoresSafeArea())
        .frame(minWidth: 740, minHeight: 512)
    }

    @ViewBuilder
    private var page: some View {
        switch model.tab {
        case .general: GeneralPage(model: model.preferences)
        case .candidates: CandidatesPage(model: model.preferences)
        case .library: LibraryPage(model: model.library)
        case .diagnostics: DiagnosticsPage(model: model.diagnostics)
        case .about: AboutPage(model: model.update)
        }
    }
}

private struct SettingsSidebar: View {
    @ObservedObject var model: SettingsModel
    @ObservedObject var library: LibraryViewModel
    @FocusState private var isFocused: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 8) {
                BrandMark(size: 28)
                Text(JuLingPaths.displayName).font(.system(size: 14, weight: .semibold))
            }
            .foregroundStyle(Theme.text)
            .padding(.horizontal, 8)
            .padding(.top, 12)
            .padding(.bottom, 16)

            VStack(spacing: 2) {
                ForEach(JuLingSettingsTab.allCases) { tab in
                    SidebarRow(
                        tab: tab,
                        isSelected: model.tab == tab,
                        badge: tab == .library ? library.needsRepairCount : 0
                    ) {
                        isFocused = true
                        model.tab = tab
                    }
                }
            }
            .focusable()
            .focused($isFocused)
            .onMoveCommand { direction in
                switch direction {
                case .up: model.moveTab(-1)
                case .down: model.moveTab(1)
                default: break
                }
            }
            Spacer(minLength: 0)
            Text("版本 \(model.update.appVersion)")
                .font(Theme.small)
                .foregroundStyle(Theme.muted)
                .padding(8)
        }
        .padding(.horizontal, 8)
        .padding(.bottom, 8)
        .frame(maxHeight: .infinity, alignment: .top)
        .background(Theme.pane.ignoresSafeArea())
    }
}

private struct SidebarRow: View {
    let tab: JuLingSettingsTab
    let isSelected: Bool
    let badge: Int
    let select: () -> Void

    var body: some View {
        Button(action: select) {
            HStack(spacing: 8) {
                Image(systemName: tab.symbolName).frame(width: 20)
                Text(tab.title)
                Spacer(minLength: 0)
                if badge > 0 {
                    Badge(text: "\(badge)", color: Theme.danger, fill: Theme.alert)
                        .monospacedDigit()
                        .accessibilityLabel("\(badge) 則待修正")
                }
            }
            .font(Theme.body.weight(isSelected ? .semibold : .regular))
            .padding(.horizontal, 8)
            .frame(height: 32)
        }
        .buttonStyle(SidebarButtonStyle(isSelected: isSelected))
        .accessibilityAddTraits(isSelected ? .isSelected : [])
    }
}

private struct SidebarButtonStyle: ButtonStyle {
    let isSelected: Bool

    func makeBody(configuration: Configuration) -> some View {
        Face(isSelected: isSelected, configuration: configuration)
    }

    private struct Face: View {
        let isSelected: Bool
        let configuration: ButtonStyleConfiguration
        @State private var isHovered = false

        var body: some View {
            let shape = RoundedRectangle(cornerRadius: Theme.fieldRadius, style: .continuous)
            configuration.label
                .foregroundStyle(isSelected ? Theme.onRow : Theme.text)
                .background(background, in: shape)
                .contentShape(shape)
                .onHover { isHovered = $0 }
        }

        private var background: Color {
            if isSelected { return Theme.row }
            if configuration.isPressed { return Theme.rowPressed }
            return isHovered ? Theme.rowHot : .clear
        }
    }
}
