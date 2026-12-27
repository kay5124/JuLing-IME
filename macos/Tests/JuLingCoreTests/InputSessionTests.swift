import AppKit
import XCTest
@testable import JuLingCore
import JuLingModels

final class InputSessionTests: XCTestCase {
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    var secure = false
    var backend: JuLingSettingsBackend!
    var engine: JuLingEngineClient!
    var session: InputSessionCoordinator!

    override func setUp() {
        super.setUp()
        backend = JuLingSettingsBackend(dataDirectory: directory)
        engine = JuLingEngineClient(dataDirectory: directory)
        session = InputSessionCoordinator(engine: engine, secureInputChecker: { [unowned self] in self.secure })
    }

    override func tearDownWithError() throws {
        session = nil
        engine = nil
        backend = nil
        if FileManager.default.fileExists(atPath: directory.path) {
            try FileManager.default.removeItem(at: directory)
        }
    }

    @discardableResult
    func key(_ code: UInt16, _ flags: NSEvent.ModifierFlags = []) -> InputResult {
        session.handle(keyCode: code, flags: flags, flagsChanged: false)
    }

    @discardableResult
    func modifier(_ code: UInt16, _ flags: NSEvent.ModifierFlags = []) -> InputResult {
        session.handle(keyCode: code, flags: flags, flagsChanged: true)
    }

    func testSettingsAppResolvesBackToTheInputMethod() {
        let app = URL(fileURLWithPath: "/tmp/Input Methods/JuLing.app")
        let settings = JuLingPaths.settingsExecutable(in: app)
            .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        XCTAssertEqual(settings.lastPathComponent, "JuLingSettings.app")
        XCTAssertEqual(JuLingPaths.inputMethodBundle(containing: settings).path, app.path)
        XCTAssertEqual(JuLingPaths.inputMethodBundle(containing: app).path, app.path)
        XCTAssertEqual(JuLingSettingsTab.requested(by: ["JuLing", "--phrases"]), .library)
        XCTAssertNil(JuLingSettingsTab.requested(by: ["JuLing"]))
    }

    func testMapping() {
        let letters: [UInt16] = [0,11,8,2,14,3,5,4,34,38,40,37,46,45,31,35,12,15,1,17,32,9,13,7,16,6]
        let numbers: [UInt16] = [29,18,19,20,21,23,22,26,28,25]
        let keypad: [UInt16] = [82,83,84,85,86,87,88,89,91,92]
        for (codes, base) in [(letters, 65), (numbers, 48), (keypad, 96)] {
            for (i, code) in codes.enumerated() {
                XCTAssertEqual(KeyMapper.map(code, [.shift, .control]), MappedKey(UInt16(base + i), true, true))
            }
        }
        for (code, vk) in [27:189,24:187,33:219,30:221,42:220,41:186,39:222,43:188,47:190,
                           44:191,50:192,49:32,36:13,76:13,48:9,51:8,117:46,53:27,123:37,
                           124:39,125:40,126:38,116:33,121:34] {
            XCTAssertEqual(KeyMapper.map(UInt16(code), [])?.vk, UInt16(vk))
        }
        XCTAssertNil(KeyMapper.map(0, .command))
        XCTAssertEqual(KeyMapper.map(43, .option), MappedKey(0xBC, false, false, true))
        XCTAssertNil(KeyMapper.map(255, []))
    }

    func testUnconfirmedSentenceNeverLeaksKeysToTheApplication() {
        let sentence: () -> Void = { [unowned self] in
            session.reset()
            for code: UInt16 in [23, 38, 44, 49] { key(code) }
            XCTAssertEqual(engine.preedit?.text, "中")
        }
        let allFlags: [NSEvent.ModifierFlags] = [[], .shift, .control, .option, [.option, .control], [.option, .shift]]
        for opensChoices in [false, true] {
            for code in UInt16(0)..<128 {
                for flags in allFlags {
                    sentence()
                    if opensChoices { key(125) }
                    XCTAssertTrue(key(code, flags).handled, "鍵碼 \(code) flags \(flags.rawValue) 漏給應用程式")
                }
            }
        }
        for code: UInt16 in [115, 119, 114, 122, 71, 255] {
            sentence()
            key(code)
            XCTAssertEqual(engine.preedit?.text, "中")
        }
        sentence()
        for code: UInt16 in [83, 65, 87] { key(code) }
        XCTAssertEqual(engine.preedit?.text, "中1.5")
        let shortcut = key(8, .command)
        XCTAssertFalse(shortcut.handled)
        XCTAssertEqual(shortcut.commit, "中1.5")
        XCTAssertNil(engine.preedit)
        XCTAssertNil(key(8, .command).commit)
        for code: UInt16 in [115, 83, 65, 117] { XCTAssertFalse(key(code).handled) }
    }

    /// 背景瀏覽器停在密碼欄時，全系統都會進入安全輸入；使用者在別的程式打的字不能因此消失。
    func testSecureInputFromAnotherProgramKeepsMixedSentence() {
        for code: UInt16 in [23, 38, 44, 49] { XCTAssertTrue(key(code).handled) }
        secure = true
        modifier(56, .shift)
        XCTAssertTrue(modifier(56).handled)
        XCTAssertTrue(engine.englishSegment)
        for code: UInt16 in [0, 11] { XCTAssertTrue(key(code).handled) }
        secure = false
        modifier(56, .shift)
        modifier(56)
        secure = true
        for code: UInt16 in [14, 38, 34, 22] { XCTAssertTrue(key(code).handled) }
        XCTAssertEqual(engine.preedit?.text, "中ab國")
        XCTAssertFalse(session.english)
        XCTAssertEqual(key(36).commit, "中ab國")
        for code: UInt16 in [23, 38, 44, 49] { key(code) }
        XCTAssertEqual(session.leave()?.commit, "中")
    }

    func testCommittedContextFollowsOnlyTheSameClientAndCaret() {
        let client = NSObject()
        for action in ["continue", "leave", "password", "client", "caret", "arrow"] {
            session.reset()
            for code: UInt16 in [0, 32, 44, 22, 13, 32, 29, 49] { key(code) }
            XCTAssertEqual(key(36).commit, "明天")
            session.committed(in: client, caret: NSRange(location: 2, length: 0))
            switch action {
            case "leave": _ = session.leave()
            case "password":
                secure = true
                XCTAssertNil(session.leave())
                secure = false
            case "client": session.checkContinuation(in: NSObject(), caret: NSRange(location: 2, length: 0))
            case "caret": session.checkContinuation(in: client, caret: NSRange(location: 1, length: 0))
            case "arrow": XCTAssertFalse(key(123).handled)
            default: session.checkContinuation(in: client, caret: NSRange(location: 2, length: 0))
            }
            for code: UInt16 in [16, 25, 21, 9, 32, 47, 49] { key(code) }
            XCTAssertEqual(engine.preedit?.text, action == "continue" ? "再修" : "在修", action)
        }
    }

    func testMovingIntoPasswordFieldNeverCommits() {
        for code: UInt16 in [23, 38, 44, 49] { key(code) }
        secure = true
        XCTAssertNil(session.leave())
        XCTAssertNil(engine.preedit)
        secure = false
        for code: UInt16 in [23, 38, 44, 49] { key(code) }
        XCTAssertEqual(session.leave()?.commit, "中")
    }

    func testShiftAndShortcuts() throws {
        modifier(60, .shift)
        modifier(60)
        XCTAssertTrue(session.english)
        XCTAssertFalse(key(0).handled)
        modifier(56, .shift)
        modifier(56)
        XCTAssertFalse(session.english)
        XCTAssertTrue(engine.fullWidth)
        modifier(56, .shift)
        XCTAssertEqual(key(49, .shift).status, "半形")
        modifier(56)
        XCTAssertFalse(session.english)
        modifier(56, .shift)
        modifier(59, [.control, .shift])
        modifier(59, .shift)
        modifier(56)
        modifier(56, .shift)
        modifier(60, .shift)
        modifier(56, .shift)
        modifier(60)
        XCTAssertFalse(session.english)
        XCTAssertFalse(key(5, [.command, .shift, .option]).handled)
        XCTAssertFalse(key(5, [.option, .shift, .control]).handled)
        XCTAssertFalse(engine.simplified)
        let toSimp = key(5, [.option, .shift])
        XCTAssertTrue(toSimp.handled)
        XCTAssertEqual(toSimp.status, "簡體")
        XCTAssertTrue(engine.simplified)
        let backTrad = key(5, [.option, .shift])
        XCTAssertTrue(backTrad.handled)
        XCTAssertEqual(backTrad.status, "繁體")
        XCTAssertFalse(engine.simplified)
        XCTAssertEqual(key(5, [.option, .shift]).status, "簡體")
        for code: UInt16 in [23,38,44,49,14,38,34,22] { key(code) }
        XCTAssertEqual(engine.preedit?.text, "中國")
        XCTAssertEqual(engine.preedit?.selection, NSRange(location: 2, length: 0))
        XCTAssertEqual(modifier(57, .capsLock).status, "半形 · 大寫")
        XCTAssertEqual(engine.preedit?.text, "中國")
        modifier(56, .shift)
        modifier(56)
        XCTAssertTrue(engine.englishSegment)
        key(0)
        XCTAssertEqual(key(36).commit, "中国a")
        try backend.saveMixedInput(false)
        engine.refreshMode()
        for code: UInt16 in [23,38,44,49] { key(code) }
        modifier(60, .shift)
        XCTAssertEqual(modifier(60).commit, "中")
        XCTAssertTrue(session.english)
    }

    func testGridMouseSelectionAndShiftCancellation() throws {
        key(32)
        key(21)
        key(125)
        key(124)
        let grid = PopupViewParser.parse(engine.popupText())
        XCTAssertTrue(grid.grid)
        XCTAssertEqual(grid.rows.count, 27)
        XCTAssertFalse(session.selectCandidate(-1).handled)
        XCTAssertFalse(session.selectCandidate(27).handled)
        let selected = try XCTUnwrap(grid.rows.dropFirst(18).first)
        XCTAssertTrue(session.selectCandidate(18).handled)
        XCTAssertEqual(engine.preedit?.text, selected.title)
        XCTAssertEqual(session.finish().commit, selected.title)
        modifier(56, .shift)
        key(0, .shift)
        modifier(56)
        XCTAssertFalse(session.english)
        XCTAssertFalse(engine.englishSegment)
        XCTAssertNil(engine.preedit)
        modifier(60, .shift)
        session.reset()
        modifier(60)
        XCTAssertFalse(session.english)
    }

    func testChangedLibraryInvalidatesImport() throws {
        let file = directory.appendingPathComponent("share.txt")
        _ = try backend.savePhrase(index: nil, code: "hi", title: "招呼", text: "早安", category: "", starred: false)
        _ = try backend.exportPhrases(to: file, indices: [])
        try backend.deletePhrases(indices: [0])
        let plan = try backend.previewImportPhrases(from: file)
        _ = try backend.savePhrase(index: nil, code: "bye", title: "結尾", text: "晚安", category: "", starred: true)
        XCTAssertThrowsError(try backend.applyImport(token: plan.token))
        XCTAssertThrowsError(try backend.applyImport(token: plan.token))
        XCTAssertEqual(try backend.loadLibrary().entries.map(\.code), ["bye"])
    }

    func testSettingsAndPhrases() throws {
        try backend.saveFullWidth(true)
        try backend.saveAutoSelect(false)
        try backend.savePrediction(false)
        try backend.saveSimplified(true)
        try backend.saveHorizontal(true)
        try backend.saveMemoryEnabled(false)
        try backend.clearMemory()
        XCTAssertEqual(try backend.loadPreferences(), PreferencesSnapshot(
            simplified: true, fullWidth: true, autoSelect: false, prediction: false,
            horizontal: true, memoryEnabled: false))
        let index = try backend.savePhrase(index: nil, code: "hi", title: "招呼", text: "您好",
                                           category: "工作", starred: true)
        XCTAssertEqual(try backend.loadLibrary().categories, ["工作"])
        try backend.organizePhrases(indices: [index], category: nil, starred: false)
        XCTAssertFalse(try backend.loadLibrary().entries[0].starred)
        let file = directory.appendingPathComponent("share.txt")
        XCTAssertEqual(try backend.exportPhrases(to: file, indices: []), 1)
        try backend.deletePhrases(indices: [index])
        let first = try backend.previewImportPhrases(from: file)
        backend.cancelImport(token: first.token)
        XCTAssertThrowsError(try backend.applyImport(token: first.token))
        let plan = try backend.previewImportPhrases(from: file)
        XCTAssertEqual(plan.added, 1)
        try backend.applyImport(token: plan.token)
        XCTAssertThrowsError(try backend.applyImport(token: plan.token))
        XCTAssertTrue(key(41, .control).handled)
        XCTAssertTrue(engine.popupText().contains("招呼"))
        XCTAssertEqual(session.selectCandidate(0).commit, "您好")
        key(41)
        key(41)
        XCTAssertTrue(engine.popupText().contains("招呼"))
        secure = true
        XCTAssertEqual(session.selectCandidate(0).commit, "您好")
        secure = false
        XCTAssertTrue(key(41, [.control, .shift]).launchPhrases)
        let report = backend.runDiagnostics()
        XCTAssertTrue(report.dataDirectoryWritable)
        XCTAssertTrue(report.fileStatuses.contains { $0.name == "phrases.txt" && $0.exists })
    }

    func testPhraseZhuyinModeMouseSelectionAndPunctuationPreedit() throws {
        _ = try backend.savePhrase(index: nil, code: "aa", title: "甲問候", text: "回覆一", category: "", starred: false)
        _ = try backend.savePhrase(index: nil, code: "bb", title: "乙稍候", text: "回覆二", category: "", starred: false)
        _ = try backend.savePhrase(index: nil, code: "cc", title: "丙感謝", text: "回覆三", category: "", starred: false)
        // 開啟話術挑選器後按 Tab 切換至注音查詢模式，滑鼠點擊第 1 與第 3 筆皆須正確送出
        XCTAssertTrue(key(41, .control).handled)
        XCTAssertTrue(key(48).handled) // Tab -> zhuyin mode
        XCTAssertEqual(session.selectCandidate(2).commit, "回覆三")
        XCTAssertTrue(key(41, .control).handled)
        XCTAssertTrue(key(48).handled)
        XCTAssertEqual(session.selectCandidate(0).commit, "回覆一")

        // 沒有組字時，標點和大寫英文直接送出，不留底線
        try backend.saveFullWidth(true)
        engine.refreshMode()
        for (code, flags, text) in [(43, .shift, "，"), (33, [], "「"), (0, .shift, "A"), (34, .shift, "I")]
            as [(UInt16, NSEvent.ModifierFlags, String)] {
            let standalone = key(code, flags)
            XCTAssertTrue(standalone.handled)
            XCTAssertEqual(standalone.commit, text)
            XCTAssertNil(engine.preedit)
            XCTAssertTrue(engine.popupText().isEmpty)
            XCTAssertFalse(key(36).handled, "Enter 直接交給應用程式")
        }

        // 中文 + 混打英文 + 空白 + 標點全程保留底線直到 Enter
        for code: UInt16 in [23, 38, 44, 49] { key(code) } // 中
        let comma = key(43, .shift)
        XCTAssertNil(comma.commit)
        XCTAssertNil(key(0, .shift).commit) // A
        XCTAssertNil(key(49).commit) // 空白不中斷組字
        XCTAssertEqual(engine.preedit?.text, "中，A ")
        XCTAssertEqual(key(36).commit, "中，A ")
        XCTAssertNil(engine.preedit)
    }

    func testShiftWithZeroKeyCodeAndOptionPunctuation() throws {
        // 模擬 macOS InputMethodKit TSM 傳入 keyCode == 0 的 flagsChanged Shift 事件
        XCTAssertFalse(session.english)
        XCTAssertFalse(modifier(0, .shift).handled)
        let toEng = modifier(0, [])
        XCTAssertTrue(toEng.handled)
        XCTAssertEqual(toEng.status, "英")
        XCTAssertTrue(session.english)

        XCTAssertFalse(modifier(0, .shift).handled)
        let toZh = modifier(0, [])
        XCTAssertTrue(toZh.handled)
        XCTAssertEqual(toZh.status, "中")
        XCTAssertFalse(session.english)

        // CapsLock 狀態變更在 keyCode == 0 時也能偵測（預設為全形標點）
        XCTAssertEqual(modifier(0, .capsLock).status, "全形 · 大寫")
        XCTAssertEqual(modifier(0, []).status, "全形")

        // Option + 標點與 Control + 標點相同（沒有組字時直接送出，組字中保留底線；不誤攔 Option+字母/方向鍵）
        XCTAssertTrue(engine.fullWidth)
        XCTAssertFalse(key(0, .option).handled)    // Option + A 放行
        XCTAssertFalse(key(123, .option).handled)  // Option + Left 放行
        let marks: [(UInt16, NSEvent.ModifierFlags, String)] = [
            (43, .option, "，"), (47, .option, "。"), (39, .option, "、"), (44, .option, "？"),
            (41, .option, "；"), (18, [.option, .shift], "！"),
        ]
        for (code, flags, text) in marks {
            XCTAssertEqual(key(code, flags).commit, text)
            XCTAssertNil(engine.preedit)
        }
        for code: UInt16 in [23, 38, 44, 49] { key(code) }
        for (code, flags, _) in marks { XCTAssertNil(key(code, flags).commit) }
        XCTAssertEqual(engine.preedit?.text, "中，。、？；！")
        XCTAssertEqual(key(36).commit, "中，。、？；！")

        try backend.saveFullWidth(false)
        engine.refreshMode()
        XCTAssertEqual(key(43, .option).commit, ",")
        XCTAssertEqual(key(41, .option).commit, ";")
        XCTAssertNil(engine.preedit)
    }

    /// Ray 2026-12-27 決定各視窗分開記，一處切英文不影響別處。
    func testLanguageStaysSeparateForEachInputField() {
        let other = InputSessionCoordinator(engine: JuLingEngineClient(dataDirectory: directory)) { false }
        modifier(56, .shift)
        modifier(56)
        XCTAssertTrue(session.english)
        XCTAssertFalse(other.english)
        XCTAssertTrue(other.handle(keyCode: 23, flags: [], flagsChanged: false).handled)
        session.reset()
        XCTAssertTrue(session.english, "離開再回來仍維持原本的模式")
    }

    func testOnlyAQuickShiftTapSwitchesLanguage() {
        var sincePointer = TimeInterval.infinity
        let session = InputSessionCoordinator(engine: engine, sincePointer: { sincePointer }) { false }
        func tap(_ duration: TimeInterval) -> InputResult {
            _ = session.handle(keyCode: 56, flags: .shift, flagsChanged: true, at: 100)
            return session.handle(keyCode: 56, flags: [], flagsChanged: true, at: 100 + duration)
        }
        XCTAssertFalse(tap(0.8).handled, "按住很久再放開不切換")
        sincePointer = 0.1
        XCTAssertFalse(tap(0.3).handled, "按住 Shift 點滑鼠選取不切換")
        XCTAssertFalse(session.english)
        sincePointer = 0.4
        XCTAssertTrue(tap(0.3).handled, "按下前的點擊不影響")
        XCTAssertTrue(session.english)
    }
}
