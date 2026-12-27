import AppKit
import XCTest
@testable import CandidateUI
@testable import JuLingModels

@MainActor
final class CandidatePanelTests: XCTestCase {
    private let screen = CGRect(x: 0, y: 0, width: 1440, height: 900)
    private let anchor = CGRect(x: 300, y: 500, width: 2, height: 20)

    /// 測試不把面板真的放上桌面，只記錄有沒有要求顯示。
    private func makeController(
        mouse: CGPoint = CGPoint(x: 700, y: 450)
    ) -> CandidatePanelController {
        let screen = screen
        return CandidatePanelController(environment: .init(
            screens: { [CandidateScreen(frame: screen, visibleFrame: screen)] },
            mouseLocation: { mouse },
            orderFront: { _ in }
        ))
    }

    private func layout(
        _ view: CandidateViewModel, _ limit: CGSize = CGSize(width: 1440, height: 900)
    ) -> CandidateLayout {
        CandidateLayout.fitting(view, in: limit)
    }

    // MARK: 面板

    func testPanelNeverTakesFocusButAcceptsClicks() {
        let panel = makeController().panel
        XCTAssertFalse(panel.canBecomeKey)
        XCTAssertFalse(panel.canBecomeMain)
        XCTAssertFalse(panel.ignoresMouseEvents)
        XCTAssertFalse(panel.hidesOnDeactivate)
        XCTAssertTrue(panel.styleMask.contains(.nonactivatingPanel))
        XCTAssertGreaterThan(panel.level.rawValue, NSWindow.Level.floating.rawValue)
        XCTAssertTrue(panel.collectionBehavior.contains([.canJoinAllSpaces, .fullScreenAuxiliary]))
    }

    func testEmptyViewModelHides() {
        let controller = makeController()
        controller.show(viewModel: Samples.words(), anchorRect: anchor)
        XCTAssertTrue(controller.isPresented)
        controller.show(viewModel: CandidateViewModel(horizontal: true), anchorRect: anchor)
        XCTAssertFalse(controller.isPresented)
        controller.show(viewModel: Samples.words(), anchorRect: anchor)
        controller.hide()
        XCTAssertFalse(controller.isPresented)
    }

    /// 螢幕睡醒後，藏著的舊面板會被系統移出全螢幕空間，再顯示也看不到。
    func testReappearingUsesFreshPanelSoItShowsOverFullScreenApps() {
        let controller = makeController()
        controller.show(viewModel: Samples.words(), anchorRect: anchor)
        let first = controller.panel
        controller.show(viewModel: Samples.words(), anchorRect: anchor)
        XCTAssertTrue(controller.panel === first, "顯示期間換面板會閃爍")
        controller.hide()
        controller.show(viewModel: Samples.words(), anchorRect: anchor)
        XCTAssertFalse(controller.panel === first)
        XCTAssertTrue(controller.panel.contentView === controller.view)
        XCTAssertEqual(controller.panel.frame.size, controller.view.layoutResult!.size)
    }

    func testPanelFrameFollowsCaretAndContentSize() {
        let controller = makeController()
        controller.show(viewModel: Samples.words(), anchorRect: anchor)
        let size = controller.view.layoutResult!.size
        XCTAssertEqual(controller.panel.frame.size, size)
        XCTAssertEqual(controller.panel.frame.minX, 300)
        XCTAssertEqual(controller.panel.frame.maxY, 494)
    }

    func testMissingCaretKeepsLastPositionInsteadOfJumpingToCorner() {
        let controller = makeController()
        controller.show(viewModel: Samples.words(), anchorRect: anchor)
        let before = controller.panel.frame
        controller.show(viewModel: Samples.words(), anchorRect: .zero)
        XCTAssertEqual(controller.panel.frame, before)
        controller.hide()
        controller.show(viewModel: Samples.words(), anchorRect: .zero)
        XCTAssertEqual(controller.panel.frame.minX, 700)
    }

    /// 電腦忙碌時，程式常在剛組字的瞬間回報不了游標；候選不能因此消失。
    func testCandidatesSurviveAProgramThatCannotReportTheCaretYet() {
        var pending: [@MainActor () -> Void] = []
        let screen = screen
        let controller = CandidatePanelController(environment: .init(
            screens: { [CandidateScreen(frame: screen, visibleFrame: screen)] },
            mouseLocation: { CGPoint(x: 700, y: 450) },
            orderFront: { _ in },
            after: { _, action in pending.append(action) }
        ))
        func runPending() {
            let actions = pending
            pending = []
            actions.forEach { $0() }
        }
        let field = NSObject()
        var caret = CGRect.zero
        func present(_ owner: NSObject, needsCaret: Bool = false) {
            controller.present(viewModel: Samples.words(), for: owner, needsCaret: needsCaret) { caret }
        }

        present(field)
        XCTAssertFalse(controller.isPresented, "第一次查不到先等一下，不閃到滑鼠旁")
        caret = anchor
        runPending()
        XCTAssertTrue(controller.isPresented)
        XCTAssertEqual(controller.panel.frame.minX, 300)
        XCTAssertTrue(pending.isEmpty)

        controller.hide(for: field)
        caret = .zero
        present(field)
        XCTAssertTrue(controller.isPresented, "同一個輸入框沿用上次位置")
        XCTAssertEqual(controller.panel.frame.minX, 300)
        caret = anchor.offsetBy(dx: 40, dy: 0)
        runPending()
        XCTAssertEqual(controller.panel.frame.minX, 340)

        caret = .zero
        let other = NSObject()
        present(other)
        XCTAssertFalse(controller.isPresented, "別的輸入框不沿用位置")
        controller.hide(for: field)
        controller.leave(field)
        runPending()
        runPending()
        XCTAssertTrue(controller.isPresented, "一直查不到就放滑鼠旁，不消失")
        XCTAssertEqual(controller.panel.frame.minX, 700)
        controller.leave(other)
        XCTAssertFalse(controller.isPresented)

        present(field)
        controller.hide(for: field)
        runPending()
        XCTAssertFalse(controller.isPresented, "收起後補查不能再冒出來")
        present(field, needsCaret: true)
        runPending()
        runPending()
        XCTAssertFalse(controller.isPresented, "純提示查不到游標就不顯示")
    }

    func testClickReportsRowIndexAcrossGroups() throws {
        let controller = makeController()
        var picked: [Int] = []
        controller.onSelectCandidate = { picked.append($0) }
        controller.show(viewModel: Samples.grid(selected: 10), anchorRect: anchor)
        for row in [0, 12, 26] {
            let item = try XCTUnwrap(controller.view.layoutResult?.items.first { $0.row == row })
            click(controller.view, at: CGPoint(x: item.frame.midX, y: item.frame.midY))
        }
        click(controller.view, at: CGPoint(x: 1, y: 1))
        XCTAssertEqual(picked, [0, 12, 26])
    }

    func testDraggingOffACandidateCancelsTheClick() {
        let controller = makeController()
        var picked: [Int] = []
        controller.onSelectCandidate = { picked.append($0) }
        controller.show(viewModel: Samples.words(), anchorRect: anchor)
        let items = controller.view.layoutResult!.items
        let start = CGPoint(x: items[0].frame.midX, y: items[0].frame.midY)
        let end = CGPoint(x: items[2].frame.midX, y: items[2].frame.midY)
        controller.view.mouseDown(with: event(.leftMouseDown, controller.view, start))
        controller.view.mouseUp(with: event(.leftMouseUp, controller.view, end))
        XCTAssertEqual(picked, [])
    }

    func testAccessibilityListsEveryCandidate() throws {
        let controller = makeController()
        var picked: Int?
        controller.onSelectCandidate = { picked = $0 }
        controller.show(viewModel: Samples.words(), anchorRect: anchor)
        let children = try XCTUnwrap(
            controller.view.accessibilityChildren() as? [NSAccessibilityElement]
        )
        XCTAssertEqual(children.map { $0.accessibilityLabel() }, ["1 好", "2 郝", "3 𡥆", "4 很好"])
        XCTAssertTrue(children[1].isAccessibilitySelected())
        XCTAssertTrue(children[3].accessibilityPerformPress())
        XCTAssertEqual(picked, 3)
    }

    // MARK: 版面

    func testVerticalRowsStackAtFullWidth() {
        let result = layout(Samples.words())
        XCTAssertEqual(result.items.count, 4)
        for (upper, lower) in zip(result.items, result.items.dropFirst()) {
            XCTAssertEqual(upper.frame.maxY, lower.frame.minY)
            XCTAssertEqual(upper.frame.width, lower.frame.width)
        }
        XCTAssertGreaterThanOrEqual(result.size.width, CandidateLayout.minWidth)
    }

    func testHorizontalRowsShareALineThenWrap() {
        let wide = layout(Samples.words(horizontal: true))
        XCTAssertEqual(Set(wide.items.map(\.frame.minY)).count, 1)
        for (before, after) in zip(wide.items, wide.items.dropFirst()) {
            XCTAssertLessThanOrEqual(before.frame.maxX, after.frame.minX)
        }
        let narrow = layout(Samples.words(horizontal: true), CGSize(width: 160, height: 900))
        XCTAssertGreaterThan(Set(narrow.items.map(\.frame.minY)).count, 1)
        XCTAssertLessThanOrEqual(narrow.size.width, 160)
    }

    func testVerticalGridHasThreeColumnsOfNine() {
        let result = layout(Samples.grid(selected: 10))
        XCTAssertEqual(result.items.count, 27)
        XCTAssertEqual(result.groups, 3)
        XCTAssertEqual(Set(result.items.map(\.frame.minX)).count, 3)
        XCTAssertEqual(Set(result.items.map(\.frame.minY)).count, 9)
    }

    func testHorizontalGridHasThreeRowsOfNine() {
        let result = layout(Samples.grid(selected: 10, horizontal: true))
        XCTAssertEqual(result.items.count, 27)
        XCTAssertEqual(result.groups, 3)
        XCTAssertEqual(Set(result.items.map(\.frame.minY)).count, 3)
        XCTAssertEqual(Set(result.items.map(\.frame.minX)).count, 9)
    }

    func testOnlySelectedGroupShowsNumbers() {
        let controller = makeController()
        var view = Samples.grid(selected: 10)
        for index in view.rows.indices { view.rows[index].number = "\(index % 9 + 1)" }
        controller.show(viewModel: view, anchorRect: anchor)
        let numbers = view.rows.indices.map(controller.view.displayedNumber)
        XCTAssertEqual(Array(numbers[9..<18]), (1...9).map(String.init))
        XCTAssertTrue((numbers[..<9] + numbers[18...]).allSatisfy(\.isEmpty))
    }

    func testGridKeepsSelectedGroupWhenNarrow() {
        var view = Samples.grid(selected: 20)
        for index in view.rows.indices { view.rows[index].title = "很長的候選詞彙\(index)" }
        let result = layout(view, CGSize(width: 260, height: 900))
        XCTAssertLessThan(result.groups, 3)
        XCTAssertTrue(result.items.contains { $0.row == 20 })
        XCTAssertLessThanOrEqual(result.size.width, 260)
    }

    func testPassivePredictionHasNoNumbersOrSelection() {
        let controller = makeController()
        let view = Samples.passive()
        XCTAssertTrue(view.passive)
        XCTAssertNil(view.selectedGroup)
        controller.show(viewModel: view, anchorRect: anchor)
        XCTAssertEqual(controller.view.displayedNumber(at: 0), "")
        let result = controller.view.layoutResult!
        XCTAssertEqual(result.number, 0)
        XCTAssertGreaterThan(result.items[0].frame.minX, CandidateLayout.passiveLead)
        XCTAssertFalse(contains(controller.view, CandidatePalette.light.select, palette: .light))
    }

    func testPhrasesStayVerticalWithColumns() {
        let result = layout(Samples.phrases(horizontal: true))
        XCTAssertEqual(result.items.count, 3)
        XCTAssertEqual(Set(result.items.map(\.frame.minX)).count, 1)
        XCTAssertGreaterThan(result.code, 0)
        XCTAssertGreaterThan(result.preview, 0)
        XCTAssertEqual(result.phraseHead?.filter, "← 全部 →")
        XCTAssertEqual(result.phraseHead?.isGuide, true)
        XCTAssertEqual(Samples.phrases().aside, "1/3")
    }

    func testPhraseHeadSeparatesFilterFromQuery() {
        XCTAssertEqual(PhraseHead("← ★ 星號 →　hi").filter, "← ★ 星號 →")
        XCTAssertEqual(PhraseHead("← ★ 星號 →　hi").text, "hi")
        XCTAssertFalse(PhraseHead("← ★ 星號 →　hi").isGuide)
        XCTAssertEqual(PhraseHead("hi").filter, "")
        XCTAssertTrue(PhraseHead("常用回覆　↑↓ 選擇　Enter 填入　Tab 注音").isGuide)
    }

    func testStatusAloneIsACompactCapsule() {
        for status in ["半形", "半形 · 大寫", "全形 · 大寫"] {
            let result = layout(PopupViewParser.parse("", status: status))
            XCTAssertTrue(result.isStatusCapsule)
            XCTAssertTrue(result.items.isEmpty)
            XCTAssertLessThan(result.size.width, CandidateLayout.minWidth)
            XCTAssertEqual(result.size.height, 32)
        }
        XCTAssertFalse(layout(CandidateViewModel(note: "無法儲存簡繁設定")).isStatusCapsule)
    }

    func testLongContentStaysInsideTheScreen() {
        let long = String(repeating: "長", count: 96)
        let lines = [long] + (1...9).map { "  \($0). \(long)" } + ["提示"]
        for limit in [CGSize(width: 1440, height: 900), CGSize(width: 640, height: 480)] {
            for horizontal in [false, true] {
                let view = PopupViewParser.parse(
                    lines.joined(separator: "\n"), horizontal: horizontal
                )
                let size = layout(view, limit).size
                XCTAssertLessThanOrEqual(size.width, limit.width)
                XCTAssertLessThanOrEqual(size.height, limit.height)
            }
        }
    }

    func testLongCompositionKeepsNewestCharacters() {
        let font = CandidateFonts(scale: 1).main
        let lines = CandidateLayout.wrapHead(String(repeating: "長", count: 200) + "尾", font, 300)
        XCTAssertEqual(lines.count, CandidateLayout.maxHeadLines)
        XCTAssertTrue(lines[0].hasPrefix("…"))
        XCTAssertTrue(lines[2].hasSuffix("尾"))
    }

    // MARK: 配色與繪製

    func testEveryTextColorIsReadable() {
        for palette in CandidatePalette.all {
            for (text, back) in [
                (palette.text, palette.back), (palette.muted, palette.back),
                (palette.accent, palette.back), (palette.accent, palette.badge),
                (palette.text, palette.hover), (palette.muted, palette.hover),
                (palette.text, palette.pressed), (palette.muted, palette.pressed),
                (palette.onSelect, palette.select), (palette.onSelectMuted, palette.select),
            ] {
                XCTAssertGreaterThanOrEqual(
                    contrast(text, back), 4.5, String(format: "%06x on %06x", text, back)
                )
            }
            XCTAssertGreaterThanOrEqual(contrast(palette.select, palette.back), 3)
        }
    }

    func testPaletteFollowsAppearanceAndContrast() {
        XCTAssertEqual(CandidatePalette.resolve(dark: false, highContrast: false), .light)
        XCTAssertEqual(CandidatePalette.resolve(dark: true, highContrast: false), .dark)
        XCTAssertEqual(CandidatePalette.resolve(dark: false, highContrast: true), .lightContrast)
        XCTAssertEqual(CandidatePalette.resolve(dark: true, highContrast: true), .darkContrast)
    }

    func testSelectedRowIsFilledInEveryPalette() {
        let controller = makeController()
        controller.show(viewModel: Samples.words(), anchorRect: anchor)
        for palette in CandidatePalette.all {
            XCTAssertTrue(contains(controller.view, palette.select, palette: palette))
            XCTAssertTrue(contains(controller.view, palette.back, palette: palette))
        }
    }

    /// 只在設定 `JULING_SNAPSHOT_DIR` 時輸出圖檔，供人工檢查畫面。
    func testWriteSnapshots() throws {
        let directory = try Snapshot.directory()
        let shots: [(String, CandidateViewModel)] = [
            ("vertical", Samples.words()), ("horizontal", Samples.words(horizontal: true)),
            ("grid", Samples.grid(selected: 10)),
            ("grid-horizontal", Samples.grid(selected: 10, horizontal: true)),
            ("passive", Samples.passive()), ("passive-horizontal", Samples.passive(horizontal: true)),
            ("phrases", Samples.phrases()), ("phrases-empty", Samples.noPhrase()),
            ("status", PopupViewParser.parse("", status: "全形 · 大寫")),
            ("note", CandidateViewModel(note: "無法儲存簡繁設定")),
        ]
        let controller = makeController()
        for (name, palette) in zip(["light", "dark", "light-hc", "dark-hc"], CandidatePalette.all) {
            for (shot, view) in shots {
                controller.show(viewModel: view, anchorRect: anchor)
                if shot == "vertical" {
                    controller.view.hovered = 0
                    controller.view.pressed = 3
                }
                controller.view.paletteOverride = palette
                try Snapshot.write(
                    Snapshot.bitmap(controller.view),
                    to: directory.appendingPathComponent("candidate-\(shot)-\(name).png")
                )
            }
        }
    }

    // MARK: 工具

    private func event(
        _ type: NSEvent.EventType, _ view: CandidateView, _ point: CGPoint
    ) -> NSEvent {
        NSEvent.mouseEvent(
            with: type, location: view.convert(point, to: nil), modifierFlags: [], timestamp: 0,
            windowNumber: view.window?.windowNumber ?? 0, context: nil, eventNumber: 0,
            clickCount: 1, pressure: 1
        )!
    }

    private func click(_ view: CandidateView, at point: CGPoint) {
        view.mouseDown(with: event(.leftMouseDown, view, point))
        view.mouseUp(with: event(.leftMouseUp, view, point))
    }

    private func contains(_ view: CandidateView, _ rgb: UInt32, palette: CandidatePalette) -> Bool {
        view.paletteOverride = palette
        let bitmap = Snapshot.bitmap(view)
        let expected = [rgb >> 16 & 0xff, rgb >> 8 & 0xff, rgb & 0xff, 0xff].map(Int.init)
        var pixel = [Int](repeating: 0, count: 4)
        for y in stride(from: 0, to: bitmap.pixelsHigh, by: 2) {
            for x in stride(from: 0, to: bitmap.pixelsWide, by: 2) {
                bitmap.getPixel(&pixel, atX: x, y: y)
                if zip(pixel, expected).allSatisfy({ abs($0 - $1) <= 2 }) { return true }
            }
        }
        return false
    }

    private func contrast(_ a: UInt32, _ b: UInt32) -> Double {
        func light(_ rgb: UInt32) -> Double {
            func channel(_ shift: UInt32) -> Double {
                let value = Double(rgb >> shift & 0xff) / 255
                return value <= 0.04045 ? value / 12.92 : pow((value + 0.055) / 1.055, 2.4)
            }
            return 0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
        }
        let (x, y) = (light(a), light(b))
        return (max(x, y) + 0.05) / (min(x, y) + 0.05)
    }
}

extension CandidatePalette {
    static let all: [CandidatePalette] = [.light, .dark, .lightContrast, .darkContrast]
}

enum Samples {
    static func words(horizontal: Bool = false) -> CandidateViewModel {
        PopupViewParser.parse(
            "今天天氣很ㄏㄠˇ\n  1. 好\n▶ 2. 郝\n  3. 𡥆\n  4. 很好",
            status: "半形", horizontal: horizontal
        )
    }

    static func grid(selected: Int, horizontal: Bool = false) -> CandidateViewModel {
        let words = Array("是事市式試世勢視室示士釋適飾氏逝誓侍恃嗜噬舐仕拭弒軾諡").map(String.init)
        let rows = words.enumerated().map { index, word in
            "\(index == selected ? "▶" : " ") \(index % 9 + 1). \(word)"
        }
        return PopupViewParser.parse(
            (["ㄕˋ  2/5", "\u{1e}GRID"] + rows).joined(separator: "\n"),
            status: "半形", horizontal: horizontal
        )
    }

    static func passive(horizontal: Bool = false) -> CandidateViewModel {
        PopupViewParser.parse("⇥ 妳好\n⇥ 你好嗎\n⇥ 你好厲害", horizontal: horizontal)
    }

    static func phrases(horizontal: Bool = false) -> CandidateViewModel {
        PopupViewParser.parse(
            """
            ← 全部 →　↑↓ 選擇　Enter 填入　Tab 注音  1/3
            ▶ 1. hi · ★ 問候  您好，很高興為您服務，請問有什麼需要協助的嗎？…
              2. ship-late · 出貨延遲  不好意思讓您久等了 ↵ 商品預計明天寄出
              3. bye · 結尾  謝謝您，祝您順心
            """,
            horizontal: horizontal
        )
    }

    static func noPhrase() -> CandidateViewModel {
        PopupViewParser.parse("← 出貨 →　abc  找不到話術")
    }
}

@MainActor
enum Snapshot {
    static func directory() throws -> URL {
        guard let path = ProcessInfo.processInfo.environment["JULING_SNAPSHOT_DIR"] else {
            throw XCTSkip("未設定 JULING_SNAPSHOT_DIR")
        }
        let url = URL(fileURLWithPath: path, isDirectory: true)
        try FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
        return url
    }

    static func bitmap(_ view: NSView, scale: Int = 2) -> NSBitmapImageRep {
        let bitmap = NSBitmapImageRep(
            bitmapDataPlanes: nil,
            pixelsWide: Int(view.bounds.width) * scale, pixelsHigh: Int(view.bounds.height) * scale,
            bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
            colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0
        )!.retagging(with: .sRGB)!
        bitmap.size = view.bounds.size
        view.cacheDisplay(in: view.bounds, to: bitmap)
        return bitmap
    }

    static func write(_ bitmap: NSBitmapImageRep, to url: URL) throws {
        try XCTUnwrap(bitmap.representation(using: .png, properties: [:])).write(to: url)
    }
}
