import XCTest
@testable import JuLingModels
@testable import JuLingSettings

@MainActor
final class PreferencesViewModelTests: XCTestCase {
    func testEveryToggleSavesToItsOwnSetting() {
        let backend = MockSettingsBackend()
        let model = PreferencesViewModel(backend: backend)
        for option in PreferenceOption.allCases {
            let value = !model.value(option)
            backend.forgetCalls()
            model.set(option, value)
            XCTAssertEqual(model.value(option), value)
            XCTAssertEqual(backend.preferences[keyPath: option.keyPath], value)
            XCTAssertEqual(backend.calls.count, 1)
        }
        XCTAssertEqual(
            PreferencesViewModel(backend: backend).snapshot, backend.preferences
        )
    }

    func testFeedbackStaysOnThePageThatChanged() {
        let model = PreferencesViewModel(backend: MockSettingsBackend())
        model.set(.horizontal, true)
        XCTAssertEqual(model.generalNotice, .success("已儲存，回到打字的視窗就會套用。"))
        XCTAssertNil(model.candidatesNotice)
    }

    func testFailedSaveRevertsAndExplains() {
        let backend = MockSettingsBackend()
        let model = PreferencesViewModel(backend: backend)
        backend.failure = JuLingBackendError("磁碟已滿")
        model.set(.simplified, true)
        XCTAssertFalse(model.value(.simplified))
        XCTAssertEqual(model.generalNotice?.isFailure, true)
        XCTAssertTrue(model.generalNotice!.text.contains("磁碟已滿"))
    }

    func testUnreadablePreferencesBlockSaving() {
        let backend = MockSettingsBackend()
        backend.failure = JuLingBackendError("讀取失敗")
        let model = PreferencesViewModel(backend: backend)
        XCTAssertEqual(model.loadError, "讀取失敗")
        backend.failure = nil
        model.set(.simplified, true)
        XCTAssertEqual(backend.calls, [])
        model.reload()
        XCTAssertNil(model.loadError)
    }

    func testClearMemoryNeedsConfirmation() {
        let backend = MockSettingsBackend()
        let model = PreferencesViewModel(backend: backend)
        model.requestClearMemory()
        XCTAssertTrue(model.isConfirmingClear)
        XCTAssertEqual(backend.calls, [])
        model.confirmClearMemory()
        XCTAssertFalse(model.isConfirmingClear)
        XCTAssertEqual(backend.calls, ["clearMemory"])
        XCTAssertEqual(model.candidatesNotice, .success("已清除選字記憶。"))
    }

    func testReloadPicksUpShortcutChanges() {
        let backend = MockSettingsBackend()
        let model = PreferencesViewModel(backend: backend)
        backend.preferences.simplified = true
        model.reload()
        XCTAssertTrue(model.value(.simplified))
    }
}

@MainActor
final class LibraryViewModelTests: XCTestCase {
    private var backend: MockSettingsBackend!
    private var dialogs: MockFileDialogs!

    override func setUp() async throws {
        backend = MockSettingsBackend()
        dialogs = MockFileDialogs()
    }

    private func makeModel(opening index: Int? = 0) -> LibraryViewModel {
        let model = LibraryViewModel(backend: backend, dialogs: dialogs)
        if let index { model.select(index) }
        backend.forgetCalls()
        return model
    }

    private func visible(_ model: LibraryViewModel) -> [Int] { model.visibleEntries.map(\.index) }

    // MARK: 搜尋、篩選、勾選

    func testOpensNeedsRepairFirst() {
        let model = makeModel(opening: nil)
        XCTAssertEqual(model.draft.index, 2)
        XCTAssertTrue(model.isRepairing)
        XCTAssertEqual(model.needsRepairCount, 1)
        XCTAssertFalse(model.isDirty)
    }

    func testSearchCoversCodeTitleTextAndRepair() {
        let model = makeModel()
        for (query, expected) in [
            ("SHIP", [1]), ("問候", [0]), ("七個工作天", [4]), ("待修正", [2]), ("沒有這個", []),
        ] {
            model.searchText = query
            XCTAssertEqual(visible(model), expected, query)
        }
    }

    func testFiltersAndCounts() {
        let model = makeModel()
        XCTAssertEqual(
            model.filters,
            [.all, .starred, .needsRepair, .category("客服"), .category("物流"), .uncategorized]
        )
        for (filter, expected) in [
            (LibraryFilter.starred, [0]), (.category("客服"), [0, 4]), (.uncategorized, [3]),
            (.needsRepair, [2]), (.all, [0, 1, 2, 3, 4]),
        ] {
            model.filter = filter
            XCTAssertEqual(visible(model), expected)
            XCTAssertEqual(model.count(filter), expected.count)
        }
    }

    func testChangingFilterUnchecksHiddenEntries() {
        let model = makeModel()
        model.toggleCheckAll()
        XCTAssertTrue(model.isAllChecked)
        model.filter = .category("客服")
        XCTAssertEqual(model.checked, [0, 4])
        XCTAssertEqual(model.notice, .info("3 則看不到了，已取消勾選。"))
        model.searchText = "退款"
        XCTAssertEqual(model.checked, [4])
        model.showAll()
        XCTAssertEqual(model.checked, [4])
        XCTAssertFalse(model.isAllChecked)
    }

    func testCheckAllOnlyTakesVisibleEntriesAndToggles() {
        let model = makeModel()
        model.filter = .category("客服")
        model.toggleCheckAll()
        XCTAssertEqual(model.checked, [0, 4])
        model.toggleCheckAll()
        XCTAssertFalse(model.isBatch)
    }

    // MARK: 單筆

    func testCreateSaveRoundTrip() {
        let model = makeModel()
        model.create()
        XCTAssertTrue(model.isNew)
        XCTAssertEqual(model.draft.code, "qa")
        model.draft.title = "營業時間"
        model.draft.text = "週一到週五\n早上九點"
        model.draft.category = " 客服 "
        model.draft.starred = true
        model.draft.code = "Hours"
        XCTAssertTrue(model.save())
        XCTAssertEqual(backend.calls, ["save new hours"])
        XCTAssertEqual(model.draft, PhraseDraft(
            index: 5, title: "營業時間", code: "hours", text: "週一到週五\n早上九點",
            category: "客服", starred: true
        ))
        XCTAssertFalse(model.isDirty)
        XCTAssertEqual(model.notice, .success("已儲存。"))
    }

    func testBlankCodeIsLeftToTheBackend() {
        let model = makeModel()
        model.create()
        model.draft.code = ""
        model.draft.title = "標題"
        model.draft.text = "內容"
        XCTAssertTrue(model.save())
        XCTAssertEqual(model.draft.code, "auto")
        model.suggestCode()
        XCTAssertEqual(model.draft.code, "qa")
    }

    func testInvalidFieldsAreExplainedAndNotSaved() {
        let model = makeModel()
        model.draft.title = " "
        model.draft.text = "\n"
        model.draft.code = "bye"
        model.draft.category = String(repeating: "長", count: 17)
        XCTAssertFalse(model.save())
        XCTAssertEqual(Set(model.fieldErrors.keys), [.title, .text, .code, .category])
        XCTAssertEqual(backend.calls, [])
        model.draft.title = "好了"
        XCTAssertNil(model.fieldErrors[.title])
        XCTAssertNotNil(model.fieldErrors[.code])
        model.draft.code = "a1"
        XCTAssertFalse(model.save())
        XCTAssertNotNil(model.fieldErrors[.code])
    }

    func testCategoryLimits() {
        XCTAssertNil(LibraryViewModel.categoryProblem(String(repeating: "長", count: 16)))
        XCTAssertNotNil(LibraryViewModel.categoryProblem(String(repeating: "長", count: 17)))
        XCTAssertNotNil(LibraryViewModel.categoryProblem("常用"))
        XCTAssertNil(LibraryViewModel.categoryProblem("未分類"))
    }

    func testFailedSaveKeepsWhatWasTyped() {
        let model = makeModel()
        model.draft.title = "改過的標題"
        backend.failure = JuLingBackendError("磁碟已滿")
        XCTAssertFalse(model.save())
        XCTAssertEqual(model.draft.title, "改過的標題")
        XCTAssertTrue(model.isDirty)
        XCTAssertEqual(model.notice?.isFailure, true)
    }

    func testSavingOutsideTheFilterShowsTheEntry() {
        let model = makeModel()
        model.filter = .category("客服")
        model.draft.category = "物流"
        XCTAssertTrue(model.save())
        XCTAssertEqual(model.filter, .all)
        XCTAssertTrue(visible(model).contains(0))
    }

    func testRepairingAnEntry() {
        let model = makeModel(opening: nil)
        XCTAssertEqual(model.draft.code, "qa")
        model.draft.title = "修好了"
        XCTAssertTrue(model.save())
        XCTAssertEqual(model.needsRepairCount, 0)
        XCTAssertFalse(model.filters.contains(.needsRepair))
    }

    func testDuplicateStartsANewDraft() {
        let model = makeModel()
        model.duplicate()
        XCTAssertTrue(model.isNew)
        XCTAssertTrue(model.isDirty)
        XCTAssertEqual(model.draft, PhraseDraft(
            index: nil, title: "問候", code: "qa", text: "您好，很高興為您服務", category: "客服"
        ))
    }

    func testNewDraftUsesCurrentFilter() {
        let model = makeModel()
        model.filter = .category("物流")
        model.create()
        XCTAssertEqual(model.draft.category, "物流")
        XCTAssertFalse(model.isDirty)
    }

    func testDeleteNeedsConfirmationThenOpensNeighbor() {
        let model = makeModel(opening: 1)
        model.requestDelete()
        XCTAssertEqual(model.prompt, .deleteCurrent)
        XCTAssertEqual(backend.calls, [])
        model.confirmDelete()
        XCTAssertEqual(backend.calls, ["delete [1]"])
        XCTAssertEqual(model.draft.index, 1)
        XCTAssertEqual(model.entries.count, 4)
    }

    func testDeletingTheLastEntryStartsADraft() {
        backend.entries = [MockSettingsBackend.samples[0]]
        let model = makeModel()
        model.requestDelete()
        model.confirmDelete()
        XCTAssertTrue(model.isNew)
        XCTAssertTrue(model.entries.isEmpty)
    }

    // MARK: 未儲存的內容

    func testLeavingUnsavedWorkAsksFirst() {
        let model = makeModel()
        model.draft.title = "改到一半"
        model.select(3)
        XCTAssertEqual(model.prompt, .unsaved(.open(3)))
        XCTAssertEqual(model.draft.index, 0)
        model.discardThenContinue(.open(3))
        XCTAssertEqual(model.draft.index, 3)
        XCTAssertEqual(backend.calls, [])

        model.draft.title = "這次要存"
        model.toggleCheck(1)
        XCTAssertFalse(model.isBatch)
        model.saveThenContinue(.check([1]))
        XCTAssertEqual(backend.calls, ["save 3 bye"])
        XCTAssertEqual(model.checked, [1])
    }

    func testFailedSaveDoesNotLeave() {
        let model = makeModel()
        model.draft.title = ""
        model.saveThenContinue(.open(3))
        XCTAssertEqual(model.draft.index, 0)
    }

    func testClosingWithUnsavedWorkAsksFirst() {
        let model = makeModel()
        var closed = 0
        model.onCloseConfirmed = { closed += 1 }
        XCTAssertTrue(model.canCloseNow())
        model.draft.text = "改到一半"
        XCTAssertFalse(model.canCloseNow())
        XCTAssertEqual(model.prompt, .unsaved(.closeWindow))
        model.discardThenContinue(.closeWindow)
        XCTAssertEqual(closed, 1)
    }

    // MARK: 批次

    func testBatchOrganizeActions() {
        let model = makeModel()
        let steps: [(LibraryViewModel) -> Void] = [
            { $0.batchCategory = "新分類"; $0.moveChecked() },
            { $0.uncategorizeChecked() },
            { $0.starChecked(true) },
            { $0.starChecked(false) },
        ]
        for step in steps {
            model.toggleCheck(3)
            model.toggleCheck(1)
            step(model)
            XCTAssertFalse(model.isBatch)
        }
        XCTAssertEqual(backend.calls, [
            "organize [1, 3] [新分類] -", "organize [1, 3] [] -",
            "organize [1, 3] - true", "organize [1, 3] - false",
        ])
        XCTAssertEqual(model.notice, .success("已將 2 則取消星號。"))
    }

    func testBatchMoveNeedsAValidCategory() {
        let model = makeModel()
        model.toggleCheck(1)
        model.moveChecked()
        XCTAssertEqual(model.notice, .info("請先選一個分類，或輸入新的分類名稱。"))
        model.batchCategory = "星號"
        model.moveChecked()
        XCTAssertEqual(model.notice?.isFailure, true)
        XCTAssertEqual(backend.calls, [])
        XCTAssertEqual(model.checked, [1])
    }

    func testNeedsRepairEntriesCannotBeOrganized() {
        let model = makeModel()
        model.toggleCheckAll()
        model.starChecked(true)
        XCTAssertEqual(backend.calls, [])
        XCTAssertEqual(model.checked.count, 5)
        XCTAssertTrue(model.notice!.text.contains("1 則「待修正」"))
    }

    func testBatchDeleteShowsCountAndConfirms() {
        let model = makeModel()
        [0, 1, 4].forEach(model.toggleCheck)
        model.requestDeleteChecked()
        XCTAssertEqual(model.title(for: .deleteChecked), "要刪除勾選的 3 則話術嗎？")
        XCTAssertTrue(model.message(for: .deleteChecked).contains("等共 3 則"))
        XCTAssertEqual(backend.calls, [])
        model.confirmDeleteChecked()
        XCTAssertEqual(backend.calls, ["delete [0, 1, 4]"])
        XCTAssertEqual(model.entries.map(\.code), ["", "bye"])
        XCTAssertFalse(model.isBatch)
    }

    // MARK: 匯入匯出

    func testImportCancelAndApply() async {
        let model = makeModel()
        dialogs.importURL = URL(fileURLWithPath: "/tmp/話術.txt")
        await model.chooseImport()
        XCTAssertEqual(model.importPreview, backend.preview)
        model.cancelImport()
        XCTAssertNil(model.importPreview)
        model.cancelImport()
        XCTAssertEqual(backend.calls, ["preview 話術.txt", "cancel token-1"])

        backend.forgetCalls()
        await model.chooseImport()
        model.confirmImport()
        model.cancelImport()
        XCTAssertEqual(backend.calls, ["preview 話術.txt", "apply token-1"])
        XCTAssertEqual(model.entries.count, 6)
        XCTAssertEqual(model.notice, .success("已新增 3 則，略過重複 2 則。"))
    }

    func testImportWithNothingNewReleasesThePlan() async {
        let model = makeModel()
        dialogs.importURL = URL(fileURLWithPath: "/tmp/a.txt")
        backend.preview = ImportPreviewModel(added: 0, skipped: 4, token: "t")
        await model.chooseImport()
        XCTAssertNil(model.importPreview)
        XCTAssertEqual(backend.calls, ["preview a.txt", "cancel t"])
        XCTAssertTrue(model.notice!.text.contains("4 則都是重複的"))
    }

    func testImportKeepsUnsavedDraft() async {
        let model = makeModel()
        model.draft.title = "改到一半"
        dialogs.importURL = URL(fileURLWithPath: "/tmp/a.txt")
        await model.chooseImport()
        model.confirmImport()
        XCTAssertEqual(model.draft.title, "改到一半")
    }

    func testDismissedFilePickerDoesNothing() async {
        let model = makeModel()
        await model.chooseImport()
        model.requestExport()
        guard case .export(let plan)? = model.prompt else { return XCTFail("應先確認匯出") }
        await model.confirmExport(plan)
        XCTAssertEqual(backend.calls, [])
        XCTAssertNil(model.notice)
        XCTAssertEqual(dialogs.suggestedName, "句翎話術.txt")
    }

    func testExportAllSkipsNeedsRepairAndCountsHidden() async throws {
        let directory = try temporaryDirectory()
        let model = makeModel()
        model.filter = .category("客服")
        model.requestExport()
        let plan = ExportPlan(indices: [0, 1, 3, 4], needsRepair: 1, isSelection: false, hidden: 2)
        XCTAssertEqual(model.prompt, .export(plan))
        XCTAssertTrue(model.message(for: .export(plan)).contains("1 則「待修正」不會匯出"))
        dialogs.exportURL = directory.appendingPathComponent("a.txt")
        await model.confirmExport(plan)
        XCTAssertEqual(backend.calls, ["export a.txt [0, 1, 3, 4]"])
        XCTAssertEqual(model.notice, .success("已匯出 4 則。"))
    }

    func testExportSelectionReplacesConfirmedFile() async throws {
        let target = try temporaryDirectory().appendingPathComponent("a.txt")
        try Data("舊".utf8).write(to: target)
        let model = makeModel()
        model.toggleCheck(1)
        model.requestExport()
        let plan = ExportPlan(indices: [1], needsRepair: 0, isSelection: true, hidden: 0)
        XCTAssertEqual(model.prompt, .export(plan))
        dialogs.exportURL = target
        await model.confirmExport(plan)
        XCTAssertEqual(model.notice, .success("已匯出 1 則。"))
        XCTAssertEqual(try String(contentsOf: target, encoding: .utf8), "匯出")
        XCTAssertEqual(model.checked, [1])
    }

    func testFailedExportLeavesExistingFileAlone() async throws {
        let target = try temporaryDirectory().appendingPathComponent("a.txt")
        try Data("舊".utf8).write(to: target)
        let model = makeModel()
        model.requestExport()
        dialogs.exportURL = target
        backend.failure = JuLingBackendError("匯出失敗")
        await model.confirmExport(ExportPlan(indices: [1], needsRepair: 0, isSelection: false, hidden: 0))
        XCTAssertEqual(model.notice?.isFailure, true)
        XCTAssertEqual(try String(contentsOf: target, encoding: .utf8), "舊")
    }

    func testExportWithNothingValidExplains() {
        backend.entries = [PhraseEntryModel(index: 0, code: "", title: "", text: "壞")]
        let model = makeModel(opening: nil)
        model.requestExport()
        XCTAssertNil(model.prompt)
        XCTAssertTrue(model.notice!.text.contains("待修正"))
    }

    func testBrokenLibraryCanBeRetried() {
        backend.failure = JuLingBackendError("分類檔損壞")
        let model = LibraryViewModel(backend: backend, dialogs: dialogs)
        XCTAssertEqual(model.loadError, "分類檔損壞")
        backend.failure = nil
        model.load()
        XCTAssertNil(model.loadError)
        XCTAssertEqual(model.entries.count, 5)
    }

    private func temporaryDirectory() throws -> URL {
        let url = FileManager.default.temporaryDirectory
            .appendingPathComponent("juling-ui-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        addTeardownBlock { try? FileManager.default.removeItem(at: url) }
        return url
    }
}

@MainActor
final class SystemViewModelTests: XCTestCase {
    func testDiagnosticsActions() {
        let backend = MockSettingsBackend()
        let model = DiagnosticsViewModel(backend: backend)
        model.loadIfNeeded()
        model.loadIfNeeded()
        XCTAssertEqual(backend.calls, ["diagnostics"])
        model.refresh()
        model.showDataFolder()
        XCTAssertEqual(backend.calls, ["diagnostics", "diagnostics", "finder /tmp/juling-test"])
        backend.forgetCalls()
        model.restartInputMethod()
        XCTAssertEqual(backend.calls, ["restart", "diagnostics"])
        backend.failure = JuLingBackendError("找不到行程")
        model.restartInputMethod()
        XCTAssertEqual(model.notice?.isFailure, true)
    }

    func testDiagnosticsFlagsProblems() {
        var report = MockSettingsBackend().runDiagnostics()
        XCTAssertFalse(DiagnosticsPage.checks(report).contains { $0.state == .bad })
        report.isInstalledInInputMethods = false
        report.dataDirectoryWritable = false
        XCTAssertEqual(DiagnosticsPage.checks(report).filter { $0.state == .bad }.count, 2)
    }

    func testEveryUpdateOutcomeIsShown() async {
        let backend = MockSettingsBackend()
        let dmg = URL(fileURLWithPath: "/tmp/JuLing-IME-macOS.dmg")
        let outcomes: [(UpdateCheckOutcome, String, String)] = [
            (.upToDate(currentVersion: "0.7.10"), "已經是最新版本", "0.7.10"),
            (.updateAvailable(tag: "v0.8.0", downloadedDMGPath: dmg), "有新版本 v0.8.0", "已下載"),
            (.deferred(message: "正在打字"), "先不更新", "正在打字"),
            (.failed(message: "連不上網路"), "沒有檢查成功", "連不上網路"),
        ]
        for (outcome, title, detail) in outcomes {
            backend.outcome = outcome
            backend.forgetCalls()
            let model = UpdateViewModel(backend: backend)
            XCTAssertEqual(model.state, .idle)
            await model.check()
            XCTAssertEqual(model.state, .finished(outcome))
            let status = UpdateStatus(state: model.state)
            XCTAssertEqual(status.title, title)
            XCTAssertTrue(status.detail.contains(detail))
            await model.installDownloadedUpdate()
            let installed = backend.calls.contains("install JuLing-IME-macOS.dmg")
            XCTAssertEqual(installed, title.hasPrefix("有新版本"))
        }
    }

    private func modelWithUpdate(_ backend: MockSettingsBackend) async -> UpdateViewModel {
        backend.outcome = .updateAvailable(
            tag: "v0.8.0", downloadedDMGPath: URL(fileURLWithPath: "/tmp/JuLing-IME-macOS.dmg")
        )
        let model = UpdateViewModel(backend: backend)
        await model.check()
        backend.forgetCalls()
        return model
    }

    func testUnsavedPhraseBlocksInstall() async {
        let backend = MockSettingsBackend()
        backend.outcome = .updateAvailable(
            tag: "v0.8.0", downloadedDMGPath: URL(fileURLWithPath: "/tmp/JuLing-IME-macOS.dmg")
        )
        let controller = SettingsWindowController(
            backend: backend, initialTab: .about, dialogs: MockFileDialogs()
        )
        let model = controller.model.update
        await model.check()
        backend.forgetCalls()
        controller.model.library.draft.title = "改到一半"
        let before = model.state

        await model.installDownloadedUpdate()

        XCTAssertEqual(model.state, before)
        XCTAssertEqual(backend.calls, [])
        XCTAssertEqual(controller.model.tab, .library)
        XCTAssertEqual(controller.model.library.prompt, .unsaved(.installUpdate))

        var installed = false
        model.onInstalled = { installed = true }
        controller.model.library.discardThenContinue(.installUpdate)
        XCTAssertEqual(controller.model.tab, .about)
        for _ in 0..<20 where !installed {
            await Task.yield()
        }
        XCTAssertTrue(installed)
        XCTAssertEqual(backend.calls, ["install JuLing-IME-macOS.dmg"])
    }

    func testInstallRunsInOrderAndCannotBeRepeated() async {
        let backend = MockSettingsBackend()
        let model = await modelWithUpdate(backend)
        var steps: [String] = []
        model.confirmBeforeInstall = {
            steps.append("confirm")
            return true
        }
        backend.whileInstalling = { [weak model] in
            guard let model else { return XCTFail("model 已釋放") }
            XCTAssertEqual(model.state, .installing(tag: "v0.8.0"))
            let status = UpdateStatus(state: model.state)
            XCTAssertEqual(status.title, "正在安裝 v0.8.0")
            XCTAssertTrue(status.detail.contains("自動重新開啟"))
            await model.installDownloadedUpdate()
            await model.check()
            steps.append("install")
        }
        model.onInstalled = { steps.append("installed") }

        await model.installDownloadedUpdate()

        XCTAssertEqual(steps, ["confirm", "install", "installed"])
        XCTAssertEqual(backend.calls, ["install JuLing-IME-macOS.dmg"])
        XCTAssertTrue(model.isInstalling)
    }

    func testFailedInstallShowsReasonAndAllowsRetry() async {
        let backend = MockSettingsBackend()
        backend.installFailure = JuLingBackendError("簽章不符")
        let model = await modelWithUpdate(backend)
        model.onInstalled = { XCTFail("安裝失敗不應重開") }

        await model.installDownloadedUpdate()

        XCTAssertEqual(model.state, .finished(.failed(message: "簽章不符")))
        let status = UpdateStatus(state: model.state, failureTitle: model.failureTitle)
        XCTAssertEqual(status.title, "沒有安裝成功")
        XCTAssertEqual(status.detail, "簽章不符")

        backend.outcome = .failed(message: "連不上網路")
        await model.check()
        XCTAssertNil(model.failureTitle)
    }
}
