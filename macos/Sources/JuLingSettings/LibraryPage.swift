import JuLingModels
import SwiftUI

struct LibraryPage: View {
    @ObservedObject var model: LibraryViewModel

    var body: some View {
        Group {
            if let error = model.loadError {
                LibraryBroken(message: error, retry: model.load)
            } else {
                HStack(spacing: 0) {
                    LibrarySidebar(model: model).frame(width: 272)
                    Rectangle().fill(Theme.border).frame(width: 1).ignoresSafeArea()
                    VStack(spacing: 0) {
                        if model.isBatch {
                            BatchPanel(model: model)
                        } else {
                            PhraseEditor(model: model)
                        }
                        if let notice = model.notice { NoticeBar(notice: notice) }
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            }
        }
        .background(Theme.back.ignoresSafeArea())
        .alert(
            model.prompt.map(model.title(for:)) ?? "",
            isPresented: Binding(
                get: { model.prompt != nil },
                set: { if !$0 { model.prompt = nil } }
            ),
            presenting: model.prompt
        ) { prompt in
            switch prompt {
            case .unsaved(let action):
                Button("儲存") { model.saveThenContinue(action) }
                Button("不儲存", role: .destructive) { model.discardThenContinue(action) }
            case .deleteCurrent:
                Button("刪除", role: .destructive, action: model.confirmDelete)
            case .deleteChecked:
                Button("刪除這 \(model.checked.count) 則", role: .destructive, action: model.confirmDeleteChecked)
            case .export(let plan):
                Button("選擇儲存位置…") { Task { await model.confirmExport(plan) } }
            }
            Button("取消", role: .cancel) {}
        } message: { prompt in
            Text(model.message(for: prompt))
        }
        .sheet(isPresented: Binding(
            get: { model.importPreview != nil },
            set: { if !$0 { model.cancelImport() } }
        )) {
            if let preview = model.importPreview {
                ImportSheet(preview: preview, confirm: model.confirmImport, cancel: model.cancelImport)
            }
        }
    }
}

struct ImportSheet: View {
    let preview: ImportPreviewModel
    let confirm: () -> Void
    let cancel: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("要匯入這些話術嗎？").font(.system(size: 15, weight: .semibold))
            HStack(spacing: 12) {
                figure("將新增", preview.added, Theme.accent)
                figure("略過重複", preview.skipped, Theme.muted)
            }
            Text("代碼或內容重複的會略過，原有話術不會被改掉。")
                .font(Theme.small)
                .foregroundStyle(Theme.muted)
            HStack(spacing: 8) {
                Spacer()
                Button("取消", action: cancel).brandButton().keyboardShortcut(.cancelAction)
                Button("匯入 \(preview.added) 則", action: confirm)
                    .brandButton(.primary)
                    .keyboardShortcut(.defaultAction)
            }
        }
        .foregroundStyle(Theme.text)
        .padding(24)
        .frame(width: 380)
        .background(Theme.back)
    }

    private func figure(_ label: String, _ count: Int, _ color: Color) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(label).font(Theme.small).foregroundStyle(Theme.muted)
            Text("\(count) 則").font(.system(size: 20, weight: .semibold)).foregroundStyle(color)
        }
        .monospacedDigit()
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .card()
        .accessibilityElement(children: .combine)
    }
}

private struct LibraryBroken: View {
    let message: String
    let retry: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Label("打不開話術庫", systemImage: "exclamationmark.triangle.fill")
                .font(Theme.heading)
                .foregroundStyle(Theme.danger)
            Text("\(message)\n原本的話術沒有被更動。")
                .foregroundStyle(Theme.text)
                .textSelection(.enabled)
            Button("重新讀取", action: retry).brandButton(.primary)
        }
        .font(Theme.body)
        .padding(32)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }
}

// MARK: 左欄

private struct LibrarySidebar: View {
    @ObservedObject var model: LibraryViewModel
    @FocusState private var isSearchFocused: Bool
    @FocusState private var isListFocused: Bool

    var body: some View {
        VStack(spacing: 0) {
            VStack(alignment: .leading, spacing: 8) {
                Text("話術庫")
                    .font(Theme.heading)
                    .foregroundStyle(Theme.text)
                    .accessibilityAddTraits(.isHeader)
                    .padding(.bottom, 4)
                searchField
                filterMenu
                if model.needsRepairCount > 0, model.filter != .needsRepair { repairBanner }
            }
            .padding(.horizontal, 12)
            .padding(.top, 12)
            .padding(.bottom, 8)

            if model.visibleEntries.isEmpty {
                emptyState
            } else {
                checkAll
                list
            }
            Rectangle().fill(Theme.border).frame(height: 1)
            HStack(spacing: 8) {
                Button("新增話術", action: model.create)
                    .brandButton(.primary)
                    .keyboardShortcut("n")
                Spacer(minLength: 0)
                Button("匯入…") { Task { await model.chooseImport() } }.brandButton()
                Button("匯出…", action: model.requestExport).brandButton()
            }
            .padding(12)
        }
    }

    private var searchField: some View {
        HStack(spacing: 6) {
            Image(systemName: "magnifyingglass").foregroundStyle(Theme.muted).accessibilityHidden(true)
            TextField("搜尋話術", text: $model.searchText, prompt: hintText("搜尋代碼、標題或內容"))
                .textFieldStyle(.plain)
                .focused($isSearchFocused)
                .accessibilityLabel("搜尋話術")
            if !model.searchText.isEmpty {
                Button { model.searchText = "" } label: {
                    Image(systemName: "xmark.circle.fill").foregroundStyle(Theme.muted)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("清除搜尋")
            }
        }
        .font(Theme.body)
        .padding(.horizontal, 8)
        .frame(height: 30)
        .fieldFrame(focused: isSearchFocused)
        .background {
            Button("搜尋話術") { isSearchFocused = true }
                .keyboardShortcut("f")
                .opacity(0)
                .accessibilityHidden(true)
        }
    }

    private var filterMenu: some View {
        Picker("分類", selection: $model.filter) {
            ForEach(model.filters, id: \.self) { filter in
                Text("\(filter == .starred ? "★ " : "")\(filter.name)（\(model.count(filter))）").tag(filter)
            }
        }
        .labelsHidden()
        .pickerStyle(.menu)
        .accessibilityLabel("分類篩選")
    }

    private var repairBanner: some View {
        Button(action: model.showNeedsRepair) {
            HStack(spacing: 6) {
                Circle().fill(Theme.danger).frame(width: 7, height: 7)
                Text("有 \(model.needsRepairCount) 則待修正").foregroundStyle(Theme.text)
                Spacer(minLength: 0)
                Text("查看").foregroundStyle(Theme.danger)
            }
            .font(Theme.small)
            .padding(.horizontal, 10)
            .frame(height: 28)
            .background(Theme.alert, in: RoundedRectangle(cornerRadius: Theme.fieldRadius))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private var checkAll: some View {
        Toggle(isOn: Binding(get: { model.isAllChecked }, set: { _ in model.toggleCheckAll() })) {
            Text(model.isAllChecked ? "取消全選" : "全選這 \(model.visibleEntries.count) 則")
                .font(Theme.small)
                .foregroundStyle(Theme.muted)
        }
        .toggleStyle(BrandCheckboxStyle())
        .padding(.horizontal, 20)
        .padding(.vertical, 4)
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var list: some View {
        ScrollViewReader { scroller in
            ScrollView {
                LazyVStack(spacing: 2) {
                    ForEach(model.visibleEntries) { entry in
                        PhraseRow(
                            entry: entry,
                            isSelected: !model.isBatch && model.draft.index == entry.index,
                            isChecked: model.checked.contains(entry.index),
                            select: {
                                isListFocused = true
                                model.select(entry.index)
                            },
                            toggle: { model.toggleCheck(entry.index) }
                        )
                        .id(entry.index)
                    }
                }
                .padding(.horizontal, 8)
                .padding(.bottom, 8)
            }
            .focusable()
            .focused($isListFocused)
            .onMoveCommand { direction in
                switch direction {
                case .up: model.moveSelection(-1)
                case .down: model.moveSelection(1)
                default: break
                }
            }
            .onChange(of: model.draft.index) { index in
                if let index { scroller.scrollTo(index) }
            }
            .accessibilityLabel("話術清單")
        }
    }

    private var emptyState: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(emptyText)
                .font(Theme.body)
                .foregroundStyle(Theme.muted)
                .fixedSize(horizontal: false, vertical: true)
            if !model.entries.isEmpty {
                Button("顯示全部話術", action: model.showAll).brandButton()
            }
        }
        .padding(20)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    private var emptyText: String {
        let query = model.searchText.trimmingCharacters(in: .whitespacesAndNewlines)
        if model.entries.isEmpty {
            return "還沒有話術。\n在右邊填好標題和回覆內容，按「儲存」就會出現在這裡。\n\n已經有話術檔？按下面的「匯入…」。"
        }
        if query.isEmpty { return "「\(model.filter.name)」裡沒有話術。" }
        return model.filter == .all
            ? "找不到「\(query)」，換個詞試試看。"
            : "「\(model.filter.name)」裡找不到「\(query)」。"
    }
}

private struct PhraseRow: View {
    let entry: PhraseEntryModel
    let isSelected: Bool
    let isChecked: Bool
    let select: () -> Void
    let toggle: () -> Void
    @State private var isHovered = false

    var body: some View {
        HStack(spacing: 8) {
            Toggle(isOn: Binding(get: { isChecked },set: { _ in toggle() })) { EmptyView() }
                .toggleStyle(BrandCheckboxStyle())
                .accessibilityLabel("勾選\(title)")
            Button(action: select) {
                VStack(alignment: .leading, spacing: 4) {
                    HStack(spacing: 4) {
                        if entry.starred {
                            Image(systemName: "star.fill")
                                .font(.system(size: 10))
                                .foregroundStyle(isSelected ? Theme.onRow : Theme.accent)
                                .accessibilityLabel("星號")
                        }
                        Text(title)
                            .font(Theme.body.weight(.medium))
                            .foregroundStyle(isSelected ? Theme.onRow : Theme.text)
                        Spacer(minLength: 4)
                        if entry.isNeedsRepair {
                            Badge(text: "待修正", color: Theme.danger, fill: Theme.alert)
                        } else {
                            Badge(text: entry.code)
                        }
                    }
                    HStack(spacing: 6) {
                        Text(preview)
                        Spacer(minLength: 0)
                        if !entry.category.isEmpty { Text(entry.category).fixedSize() }
                    }
                    .font(Theme.small)
                    .foregroundStyle(isSelected ? Theme.onRowMuted : Theme.muted)
                }
                .lineLimit(1)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityAddTraits(isSelected ? .isSelected : [])
        }
        .padding(.horizontal, 12)
        .frame(height: 52)
        .background(background, in: RoundedRectangle(cornerRadius: Theme.fieldRadius))
        .onHover { isHovered = $0 }
    }

    private var title: String { entry.title.isEmpty ? "待修正的話術" : entry.title }
    private var preview: String { entry.text.replacingOccurrences(of: "\n", with: " ↵ ") }

    private var background: Color {
        if isSelected { return Theme.row }
        return isHovered || isChecked ? Theme.rowHot : .clear
    }
}

// MARK: 右欄：單筆編輯

private struct PhraseEditor: View {
    @ObservedObject var model: LibraryViewModel
    @FocusState private var focus: PhraseField?

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 4) {
                Text(heading)
                    .font(.system(size: 17, weight: .semibold))
                    .foregroundStyle(Theme.text)
                    .accessibilityAddTraits(.isHeader)
                Spacer(minLength: 8)
                Button { model.draft.starred.toggle() } label: {
                    Label(
                        model.draft.starred ? "已標星號" : "標星號",
                        systemImage: model.draft.starred ? "star.fill" : "star"
                    )
                }
                .brandButton(.plain)
                .accessibilityAddTraits(model.draft.starred ? .isSelected : [])
            }
            if model.isRepairing {
                Text("這一則的格式有問題，打字時叫不出來。檢查下面的內容後按「儲存」就會修好，儲存前會自動備份。")
                    .font(Theme.small)
                    .foregroundStyle(Theme.text)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(10)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(Theme.alert, in: RoundedRectangle(cornerRadius: Theme.fieldRadius))
            }
            field("標題", .title) {
                TextField("標題", text: $model.draft.title, prompt: hintText("例如「問候」"))
                    .accessibilityLabel("標題")
                    .singleLine(focus == .title, failed(.title))
            }
            HStack(alignment: .top, spacing: 12) {
                field("快捷代碼", .code) {
                    HStack(spacing: 4) {
                        TextField("快捷代碼", text: $model.draft.code, prompt: hintText("留空會自動產生"))
                            .textFieldStyle(.plain)
                            .accessibilityLabel("快捷代碼")
                        Button(action: model.suggestCode) { Image(systemName: "wand.and.stars") }
                            .buttonStyle(.plain)
                            .foregroundStyle(Theme.accent)
                            .help("自動建議代碼")
                            .accessibilityLabel("自動建議代碼")
                    }
                    .fieldRow(focus == .code, failed(.code))
                }
                field("分類", .category) {
                    CategoryField(text: $model.draft.category, categories: model.categories, placeholder: "未分類")
                        .fieldRow(focus == .category, failed(.category))
                }
            }
            field("回覆內容", .text) {
                TextEditor(text: $model.draft.text)
                    .font(.system(size: 14))
                    .foregroundStyle(Theme.text)
                    .accessibilityLabel("回覆內容")
                    .scrollContentBackground(.hidden)
                    .padding(.horizontal, 4)
                    .padding(.vertical, 8)
                    .frame(maxWidth: .infinity, minHeight: 96, maxHeight: .infinity)
                    .fieldFrame(focused: focus == .text, failed: failed(.text))
            }
            ViewThatFits(in: .horizontal) {
                actions(compact: false)
                actions(compact: true)
            }
        }
        .padding(.horizontal, 24)
        .padding(.top, 12)
        .padding(.bottom, 20)
        .onChange(of: model.draft.index) { index in
            if index == nil { focus = .title }
        }
    }

    private var heading: String {
        if model.isNew { return "新增話術" }
        return model.isRepairing ? "待修正" : "修改話術"
    }

    private func failed(_ field: PhraseField) -> Bool { model.fieldErrors[field] != nil }

    private func field(
        _ label: String, _ key: PhraseField, @ViewBuilder content: () -> some View
    ) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(label).font(Theme.small.weight(.medium)).foregroundStyle(Theme.muted)
            content().focused($focus, equals: key)
            if let error = model.fieldErrors[key] {
                Text(error)
                    .font(Theme.small)
                    .foregroundStyle(Theme.danger)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func actions(compact: Bool) -> some View {
        HStack(spacing: 8) {
            Button("儲存") { model.save() }
                .brandButton(.primary)
                .keyboardShortcut("s")
                .disabled(!model.isDirty && !model.isRepairing)
            if model.isDirty || (model.isNew && !model.entries.isEmpty) {
                Button(model.isNew ? "取消新增" : "取消修改", action: model.revert).brandButton()
            }
            Spacer(minLength: 0)
            if !model.isNew {
                action("複製為新話術", "plus.square.on.square", .plain, compact, model.duplicate)
                action("刪除此則", "trash", .plainDestructive, compact, model.requestDelete)
            }
        }
    }

    @ViewBuilder
    private func action(
        _ title: String, _ symbol: String, _ kind: BrandButtonStyle.Kind, _ compact: Bool,
        _ perform: @escaping () -> Void
    ) -> some View {
        if compact {
            Button(action: perform) { Image(systemName: symbol) }
                .brandButton(kind)
                .help(title)
                .accessibilityLabel(title)
        } else {
            Button(action: perform) { Label(title, systemImage: symbol) }.brandButton(kind)
        }
    }
}

private struct CategoryField: View {
    @Binding var text: String
    let categories: [String]
    let placeholder: String

    var body: some View {
        HStack(spacing: 4) {
            TextField("分類", text: $text, prompt: hintText(placeholder))
                .textFieldStyle(.plain)
                .accessibilityLabel("分類")
            Menu {
                Button(LibraryViewModel.uncategorizedName) { text = LibraryViewModel.uncategorizedName }
                if !categories.isEmpty { Divider() }
                ForEach(categories, id: \.self) { name in Button(name) { text = name } }
            } label: {
                Image(systemName: "chevron.down")
            }
            .menuStyle(.borderlessButton)
            .menuIndicator(.hidden)
            .fixedSize()
            .foregroundStyle(Theme.muted)
            .accessibilityLabel("選擇既有分類")
        }
    }
}

private extension View {
    func singleLine(_ focused: Bool, _ failed: Bool) -> some View {
        textFieldStyle(.plain).fieldRow(focused, failed)
    }

    func fieldRow(_ focused: Bool, _ failed: Bool) -> some View {
        font(Theme.body)
            .foregroundStyle(Theme.text)
            .padding(.horizontal, 8)
            .frame(height: 30)
            .fieldFrame(focused: focused, failed: failed)
    }
}

// MARK: 右欄：批次整理

private struct BatchPanel: View {
    @ObservedObject var model: LibraryViewModel
    @FocusState private var isCategoryFocused: Bool

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                HStack {
                    Text("已勾選 \(model.checked.count) 則")
                        .font(.system(size: 17, weight: .semibold))
                        .monospacedDigit()
                        .foregroundStyle(Theme.text)
                        .accessibilityAddTraits(.isHeader)
                    Spacer(minLength: 8)
                    Button("取消勾選", action: model.uncheckAll).brandButton(.plain)
                }
                Text("只會處理左邊打勾的話術。換搜尋或分類後，看不到的會自動取消勾選。")
                    .font(Theme.small)
                    .foregroundStyle(Theme.muted)
                    .fixedSize(horizontal: false, vertical: true)

                section("分類") {
                    CategoryField(
                        text: $model.batchCategory, categories: model.categories,
                        placeholder: "選擇或輸入新分類"
                    )
                    .focused($isCategoryFocused)
                    .fieldRow(isCategoryFocused, false)
                    HStack(spacing: 8) {
                        Button("移到這個分類", action: model.moveChecked).brandButton(.primary)
                        Button("移回未分類", action: model.uncategorizeChecked).brandButton()
                    }
                }
                section("星號") {
                    HStack(spacing: 8) {
                        Button { model.starChecked(true) } label: {
                            Label("加星號", systemImage: "star.fill")
                        }
                        .brandButton()
                        Button { model.starChecked(false) } label: {
                            Label("取消星號", systemImage: "star.slash")
                        }
                        .brandButton()
                    }
                }
                section("刪除") {
                    Button("刪除這 \(model.checked.count) 則…", action: model.requestDeleteChecked)
                        .brandButton(.destructive)
                }
            }
            .padding(.horizontal, 24)
            .padding(.top, 12)
            .padding(.bottom, 20)
        }
    }

    private func section(_ title: String, @ViewBuilder content: () -> some View) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(title).font(Theme.section).foregroundStyle(Theme.text)
            content()
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .card()
    }
}
