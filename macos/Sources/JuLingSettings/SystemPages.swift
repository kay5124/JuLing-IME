import JuLingModels
import SwiftUI

struct DiagnosticsPage: View {
    @ObservedObject var model: DiagnosticsViewModel

    var body: some View {
        SettingsPage(title: "診斷", notice: model.notice) {
            if let report = model.report {
                if !report.summary.isEmpty {
                    Text(report.summary)
                        .font(Theme.body)
                        .foregroundStyle(Theme.text)
                        .textSelection(.enabled)
                        .fixedSize(horizontal: false, vertical: true)
                }
                CardRows(items: Self.checks(report)) { CheckRow(check: $0) }
                SectionTitle(text: "設定檔")
                if report.fileStatuses.isEmpty {
                    EmptyNote(text: "還沒有設定檔，改過設定後就會出現。")
                } else {
                    CardRows(items: report.fileStatuses) { file in
                        CheckRow(check: Check(
                            title: file.name,
                            detail: file.detail.isEmpty ? (file.exists ? "正常" : "尚未建立") : file.detail,
                            state: file.exists ? .good : .neutral
                        ))
                    }
                }
                SectionTitle(text: "執行中的輸入法")
                if report.runningIMEProcesses.isEmpty {
                    EmptyNote(text: "目前沒有執行中的句翎注音。切換到句翎注音後會自動啟動。")
                } else {
                    Text(report.runningIMEProcesses.joined(separator: "\n"))
                        .font(.system(size: 12, design: .monospaced))
                        .foregroundStyle(Theme.text)
                        .textSelection(.enabled)
                        .padding(16)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .card()
                }
            }
            HStack(spacing: 8) {
                Button("重新檢查", action: model.refresh).brandButton(.primary)
                Button("在 Finder 顯示資料夾", action: model.showDataFolder).brandButton()
                Button("重新啟動輸入法", action: model.restartInputMethod).brandButton()
            }
            .padding(.top, 8)
        }
        .onAppear(perform: model.loadIfNeeded)
    }

    static func checks(_ report: DiagnosticsReport) -> [Check] {
        [
            Check(
                title: "版本",
                detail: "句翎注音 \(report.appVersion)　引擎 \(report.engineVersion)",
                state: .neutral
            ),
            Check(
                title: "安裝位置",
                detail: report.isInstalledInInputMethods
                    ? report.installPath
                    : "\(report.installPath)\n不在輸入法資料夾，請重新安裝到「資源庫 › Input Methods」。",
                state: report.isInstalledInInputMethods ? .good : .bad
            ),
            Check(
                title: "資料夾",
                detail: report.dataDirectoryWritable
                    ? report.dataDirectoryPath
                    : "\(report.dataDirectoryPath)\n無法寫入，設定和話術會存不起來。請檢查資料夾權限。",
                state: report.dataDirectoryWritable ? .good : .bad
            ),
        ]
    }
}

struct Check: Identifiable, Equatable {
    enum State { case good, bad, neutral }

    let title: String
    let detail: String
    let state: State

    var id: String { title }
}

private struct CheckRow: View {
    let check: Check

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 12) {
            Image(systemName: symbol)
                .foregroundStyle(color)
                .frame(width: 16)
                .accessibilityLabel(label)
            Text(check.title)
                .foregroundStyle(Theme.text)
                .lineLimit(1)
                .frame(width: 168, alignment: .leading)
            Text(check.detail)
                .foregroundStyle(check.state == .bad ? Theme.danger : Theme.muted)
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .font(Theme.body)
        .accessibilityElement(children: .combine)
    }

    private var symbol: String {
        switch check.state {
        case .good: return "checkmark.circle.fill"
        case .bad: return "exclamationmark.triangle.fill"
        case .neutral: return "circle.dotted"
        }
    }

    private var color: Color {
        switch check.state {
        case .good: return Theme.ok
        case .bad: return Theme.danger
        case .neutral: return Theme.muted
        }
    }

    private var label: String {
        switch check.state {
        case .good: return "正常"
        case .bad: return "有問題"
        case .neutral: return "資訊"
        }
    }
}

private struct EmptyNote: View {
    let text: String

    var body: some View {
        Text(text)
            .font(Theme.body)
            .foregroundStyle(Theme.muted)
            .padding(16)
            .frame(maxWidth: .infinity, alignment: .leading)
            .card()
    }
}

struct AboutPage: View {
    @ObservedObject var model: UpdateViewModel

    var body: some View {
        SettingsPage(title: "關於與更新") {
            HStack(spacing: 16) {
                BrandMark(size: 64)
                VStack(alignment: .leading, spacing: 4) {
                    Text(JuLingPaths.displayName)
                        .font(.system(size: 17, weight: .semibold))
                        .foregroundStyle(Theme.text)
                    Text("版本 \(model.appVersion)　引擎 \(model.engineVersion)")
                        .foregroundStyle(Theme.muted)
                        .textSelection(.enabled)
                }
            }
            .font(Theme.body)
            .padding(.vertical, 4)

            VStack(alignment: .leading, spacing: 12) {
                UpdateStatus(state: model.state, failureTitle: model.failureTitle)
                HStack(spacing: 8) {
                    if isUpdateReady || model.isInstalling {
                        Button(model.isInstalling ? "安裝中…" : "立即安裝更新") {
                            Task { await model.installDownloadedUpdate() }
                        }
                        .brandButton(.primary)
                        .disabled(model.isInstalling)
                    }
                    Button(model.state == .checking ? "檢查中…" : "立即檢查更新") {
                        Task { await model.check() }
                    }
                    .brandButton(isUpdateReady || model.isInstalling ? .secondary : .primary)
                    .disabled(model.state == .checking || model.isInstalling)
                }
            }
            .font(Theme.body)
            .padding(16)
            .frame(maxWidth: .infinity, alignment: .leading)
            .card()

            SectionTitle(text: "授權致謝")
            VStack(alignment: .leading, spacing: 8) {
                Text("詞庫與注音資料來自 OpenVanilla 的小麥注音 McBopomofo，以 MIT License 授權。")
                    .foregroundStyle(Theme.text)
                Text("Copyright © 2022 and onwards The McBopomofo Authors")
                    .foregroundStyle(Theme.muted)
                Link(
                    "github.com/openvanilla/McBopomofo",
                    destination: URL(string: "https://github.com/openvanilla/McBopomofo")!
                )
                .foregroundStyle(Theme.accent)
            }
            .font(Theme.body)
            .fixedSize(horizontal: false, vertical: true)
            .padding(16)
            .frame(maxWidth: .infinity, alignment: .leading)
            .card()
        }
    }

    private var isUpdateReady: Bool {
        if case .finished(.updateAvailable) = model.state { return true }
        return false
    }
}

struct UpdateStatus: View {
    let state: UpdateViewModel.State
    var failureTitle: String?

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            if isBusy {
                ProgressView().controlSize(.small)
            } else {
                Image(systemName: symbol).foregroundStyle(color)
            }
            VStack(alignment: .leading, spacing: 4) {
                Text(title).font(Theme.section).foregroundStyle(Theme.text)
                Text(detail)
                    .foregroundStyle(Theme.muted)
                    .textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .accessibilityElement(children: .combine)
    }

    var title: String {
        switch state {
        case .idle: return "軟體更新"
        case .checking: return "正在檢查有沒有新版本"
        case .installing(let tag): return "正在安裝 \(tag)"
        case .finished(.upToDate): return "已經是最新版本"
        case .finished(.updateAvailable(let tag, _)): return "有新版本 \(tag)"
        case .finished(.deferred): return "先不更新"
        case .finished(.failed): return failureTitle ?? "沒有檢查成功"
        }
    }

    var detail: String {
        switch state {
        case .idle: return "檢查時會連上網路，不會自動安裝。"
        case .checking: return "請稍候，下載和驗證可能需要一點時間。"
        case .installing: return "正在原地更新句翎注音，完成後會自動重新開啟設定視窗。"
        case .finished(.upToDate(let version)): return "目前使用的是 \(version)。"
        case .finished(.updateAvailable):
            return "安裝檔已下載並通過簽章驗證。按「立即安裝更新」會自動完成安裝並重新開啟設定。"
        case .finished(.deferred(let message)), .finished(.failed(let message)): return message
        }
    }

    private var symbol: String {
        switch state {
        case .idle, .checking, .installing: return "arrow.triangle.2.circlepath"
        case .finished(.upToDate): return "checkmark.circle.fill"
        case .finished(.updateAvailable): return "arrow.down.circle.fill"
        case .finished(.deferred): return "clock.fill"
        case .finished(.failed): return "exclamationmark.triangle.fill"
        }
    }

    private var isBusy: Bool {
        switch state {
        case .checking, .installing: return true
        default: return false
        }
    }

    private var color: Color {
        switch state {
        case .finished(.upToDate): return Theme.ok
        case .finished(.failed): return Theme.danger
        default: return Theme.accent
        }
    }
}
