import AppKit
import SwiftUI

struct InstallerView: View {
    static let size = CGSize(width: 460, height: 380)

    @ObservedObject var model: InstallerModel
    let icon: NSImage
    let close: () -> Void

    var body: some View {
        VStack(spacing: 0) {
            VStack(spacing: 0) {
                Image(nsImage: icon)
                    .resizable()
                    .frame(width: 88, height: 88)
                    .accessibilityHidden(true)
                Text(title)
                    .font(Theme.heading)
                    .foregroundStyle(Theme.text)
                    .padding(.top, 16)
                Text(detail)
                    .font(Theme.body)
                    .foregroundStyle(Theme.muted)
                    .multilineTextAlignment(.center)
                    .lineSpacing(4)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.top, 8)
                status
                    .frame(height: 36)
                    .padding(.top, 12)
            }
            .padding(.horizontal, 40)
            .frame(maxWidth: .infinity, maxHeight: .infinity)

            Rectangle().fill(Theme.border).frame(height: 1)
            HStack(spacing: 8) {
                Text("版本 \(model.version)")
                    .font(Theme.small)
                    .foregroundStyle(Theme.muted)
                Spacer()
                buttons
            }
            .padding(.horizontal, 20)
            .frame(height: 60)
            .background(Theme.back)
        }
        .frame(width: Self.size.width, height: Self.size.height)
        .background(Theme.pane)
    }

    private var title: String {
        switch model.step {
        case .ready, .failed: return model.isUpdate ? "更新句翎注音" : "安裝句翎注音"
        case .installing: return "正在安裝…"
        case .done: return "句翎注音已安裝"
        }
    }

    private var detail: String {
        switch model.step {
        case .ready where model.isUpdate:
            return "會從 \(model.installedVersion ?? "") 更新到 \(model.version)。\n你的話術與設定都會保留。"
        case .ready, .failed:
            return "只安裝在你的帳號，不需要輸入密碼。\n安裝後會自動啟用並打開設定。"
        case .installing:
            return "通常只要幾秒，請不要關閉這個視窗。"
        case .done:
            return "從螢幕右上角的輸入法選單選「句翎注音」就能開始打字。\n找不到時，請到「系統設定 → 鍵盤 → 文字輸入」\n按「編輯」，再按「＋」加入。"
        }
    }

    @ViewBuilder private var status: some View {
        switch model.step {
        case .installing:
            ProgressView().controlSize(.small).tint(Theme.accent)
        case .failed(let message):
            Text(message)
                .font(Theme.body)
                .foregroundStyle(Theme.danger)
                .multilineTextAlignment(.center)
                .padding(.horizontal, 16)
                .padding(.vertical, 8)
                .background(Theme.alert, in: RoundedRectangle(cornerRadius: Theme.fieldRadius, style: .continuous))
        case .ready, .done:
            Color.clear
        }
    }

    @ViewBuilder private var buttons: some View {
        switch model.step {
        case .done:
            Button("完成", action: close)
                .buttonStyle(BrandButtonStyle(kind: .primary))
                .keyboardShortcut(.defaultAction)
        case .ready, .installing, .failed:
            Button("取消", action: close)
                .buttonStyle(BrandButtonStyle())
                .keyboardShortcut(.cancelAction)
                .disabled(model.step == .installing)
            Button(primaryTitle) { Task { await model.start() } }
                .buttonStyle(BrandButtonStyle(kind: .primary))
                .keyboardShortcut(.defaultAction)
                .disabled(model.step == .installing)
        }
    }

    private var primaryTitle: String {
        if case .failed = model.step { return "再試一次" }
        return model.isUpdate ? "更新" : "安裝"
    }
}
