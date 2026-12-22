import SwiftUI

struct GeneralPage: View {
    @ObservedObject var model: PreferencesViewModel

    var body: some View {
        SettingsPage(title: "一般", notice: model.generalNotice) {
            PreferenceCard(model: model, options: PreferenceOption.general)
            SectionTitle(text: "快捷鍵")
            CardRows(items: Shortcut.all) { shortcut in
                HStack(spacing: 12) {
                    Text(shortcut.title).foregroundStyle(Theme.text)
                    Spacer(minLength: 12)
                    ShortcutKeys(shortcut: shortcut)
                }
                .font(Theme.body)
                .accessibilityElement(children: .combine)
            }
        }
    }
}

struct CandidatesPage: View {
    @ObservedObject var model: PreferencesViewModel

    var body: some View {
        SettingsPage(title: "選字", notice: model.candidatesNotice) {
            PreferenceCard(model: model, options: PreferenceOption.candidates)
            HStack(spacing: 16) {
                VStack(alignment: .leading, spacing: 4) {
                    Text("清除選字記憶").foregroundStyle(Theme.text)
                    Text("忘記你選過的字，回到一開始的排序。")
                        .font(Theme.small)
                        .foregroundStyle(Theme.muted)
                }
                Spacer(minLength: 12)
                Button("清除選字記憶…", action: model.requestClearMemory)
                    .brandButton(.destructive)
            }
            .font(Theme.body)
            .padding(16)
            .card()
        }
        .alert("要清除選字記憶嗎？", isPresented: $model.isConfirmingClear) {
            Button("清除", role: .destructive, action: model.confirmClearMemory)
            Button("取消", role: .cancel) {}
        } message: {
            Text("話術庫和其他設定不會變動。清除後無法復原。")
        }
    }
}

private struct PreferenceCard: View {
    @ObservedObject var model: PreferencesViewModel
    let options: [PreferenceOption]

    var body: some View {
        if let error = model.loadError {
            VStack(alignment: .leading, spacing: 12) {
                Label("讀不到目前的設定", systemImage: "exclamationmark.triangle.fill")
                    .font(Theme.section)
                    .foregroundStyle(Theme.danger)
                Text(error).foregroundStyle(Theme.text).textSelection(.enabled)
                Button("重新讀取", action: model.reload).brandButton()
            }
            .font(Theme.body)
            .padding(16)
            .frame(maxWidth: .infinity, alignment: .leading)
            .card()
        } else {
            CardRows(items: options) { option in
                Toggle(isOn: Binding(
                    get: { model.value(option) },
                    set: { model.set(option, $0) }
                )) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text(option.title).font(Theme.body).foregroundStyle(Theme.text)
                        Text(option.hint)
                            .font(Theme.small)
                            .foregroundStyle(Theme.muted)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .toggleStyle(BrandSwitchStyle())
            }
        }
    }
}

struct Shortcut: Identifiable, Equatable {
    let title: String
    /// 每一組是一種按法，彼此以「或」隔開。
    let choices: [[String]]

    var id: String { title }

    static let all = [
        Shortcut(title: "切換中文和英文", choices: [["⇧ Shift"]]),
        Shortcut(title: "切換繁體和簡體", choices: [["⌥", "⇧", "G"]]),
        Shortcut(title: "切換半形和全形標點", choices: [["⇧", "空白鍵"]]),
        Shortcut(title: "輸入中文標點", choices: [["⌃", "標點"], ["⌥", "標點"]]),
        Shortcut(title: "叫出話術", choices: [["⌃", ";"], [";;"]]),
        Shortcut(title: "編輯話術庫", choices: [["⌃", "⇧", ";"]]),
        Shortcut(title: "換成其他輸入法", choices: [["⌃", "空白鍵"]]),
    ]
}

private struct ShortcutKeys: View {
    let shortcut: Shortcut

    var body: some View {
        HStack(spacing: 4) {
            ForEach(Array(shortcut.choices.enumerated()), id: \.offset) { position, keys in
                if position > 0 {
                    Text("或").font(Theme.small).foregroundStyle(Theme.muted).padding(.horizontal, 4)
                }
                ForEach(Array(keys.enumerated()), id: \.offset) { order, key in
                    if order > 0 {
                        Text("+").font(Theme.small).foregroundStyle(Theme.muted)
                    }
                    Text(key)
                        .font(Theme.small.weight(.medium))
                        .foregroundStyle(Theme.text)
                        .padding(.horizontal, 8)
                        .frame(minWidth: 24, minHeight: 22)
                        .background(Theme.pane, in: RoundedRectangle(cornerRadius: 5))
                        .overlay { RoundedRectangle(cornerRadius: 5).strokeBorder(Theme.border) }
                }
            }
        }
    }
}
