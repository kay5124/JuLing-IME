import CandidateUI
import Carbon
import Cocoa
import InputMethodKit
import JuLingCore
import JuLingModels

@objc(JuLingInputController)
final class JuLingInputController: IMKInputController {
    private let engine = JuLingEngineClient()
    private lazy var session = InputSessionCoordinator(
        engine: engine,
        sincePointer: {
            [CGEventType.leftMouseDown, .rightMouseDown]
                .map { CGEventSource.secondsSinceLastEventType(.combinedSessionState, eventType: $0) }
                .min() ?? .infinity
        },
        secureInputChecker: { IsSecureEventInputEnabled() }
    )
    private var epoch: UInt64 = 0
    private var marked = false
    private var active = false
    private var observing = false
    private let replacement = NSRange(location: NSNotFound, length: 0)

    @MainActor private static let panel = CandidatePanelController()

    override func recognizedEvents(_ sender: Any!) -> Int {
        Int(NSEvent.EventTypeMask([.keyDown, .flagsChanged]).rawValue)
    }

    override func handle(_ event: NSEvent!, client sender: Any!) -> Bool {
        MainActor.assumeIsolated {
            guard let event, let client = textClient(sender) else {
                discard()
                return false
            }
            active = true
            session.checkContinuation(in: client, caret: client.selectedRange())
            let result = session.handle(keyCode: event.keyCode, flags: event.modifierFlags,
                                        flagsChanged: event.type == .flagsChanged,
                                        repeating: event.type == .keyDown && event.isARepeat,
                                        at: event.timestamp)
            apply(result, client)
            return result.handled
        }
    }

    override func activateServer(_ sender: Any!) {
        super.activateServer(sender)
        if !active { session.reset() }
        active = true
        if !observing {
            DistributedNotificationCenter.default().addObserver(
                self, selector: #selector(settingsChanged(_:)),
                name: JuLingPaths.preferencesChangedNotification, object: nil, suspensionBehavior: .coalesce
            )
            observing = true
        }
        engine.refreshMode()
        MainActor.assumeIsolated { remindEnglish() }
    }

    /// 選單列圖示不分中英，切回輸入框時若仍是英文模式，在游標旁提示一次。
    @MainActor private func remindEnglish() {
        guard session.english, engine.preedit == nil else { return }
        epoch &+= 1
        let generation = epoch
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.15) { [weak self] in
            guard let self, self.epoch == generation, self.active, self.session.english,
                  let client = self.client() else { return }
            self.present("", status: "英", client, needsCaret: true)
        }
    }

    @objc private func settingsChanged(_ notification: Notification) {
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            self.engine.refreshMode()
            if self.active, let client = self.client(), self.marked || !self.engine.popupText().isEmpty {
                self.render(client)
            }
        }
    }

    override func commitComposition(_ sender: Any!) {
        MainActor.assumeIsolated {
            guard let client = textClient(sender), let result = session.leave() else { return discard() }
            replaceMarkedText(result.commit, client)
            hide()
        }
    }

    private func textClient(_ sender: Any!) -> IMKTextInput? {
        sender as? IMKTextInput ?? client()
    }

    override func deactivateServer(_ sender: Any!) {
        active = false
        commitComposition(sender)
        MainActor.assumeIsolated { Self.panel.leave(self) }
        super.deactivateServer(sender)
    }

    override func inputControllerWillClose() {
        active = false
        DistributedNotificationCenter.default().removeObserver(self)
        MainActor.assumeIsolated { discard() }
        super.inputControllerWillClose()
    }

    @MainActor private func discard() {
        session.reset()
        marked = false
        hide()
    }

    @MainActor private func hide() {
        epoch &+= 1
        Self.panel.hide(for: self)
    }

    @MainActor private func finish(_ client: IMKTextInput) {
        replaceMarkedText(session.finish().commit, client)
        hide()
    }

    @MainActor private func replaceMarkedText(_ commit: String?, _ client: IMKTextInput) {
        let wasMarked = marked
        marked = false
        if let commit, !commit.isEmpty {
            client.insertText(commit, replacementRange: replacement)
        } else if wasMarked {
            client.setMarkedText("", selectionRange: NSRange(location: 0, length: 0), replacementRange: replacement)
        }
    }

    @MainActor private func apply(_ result: InputResult, _ client: IMKTextInput) {
        if result.launchPhrases {
            finish(client)
            launch("--phrases")
        } else if result.handled || result.status != nil || result.commit != nil {
            if let text = result.commit {
                replaceMarkedText(text, client)
                session.committed(in: client, caret: client.selectedRange())
            }
            render(client, status: result.status)
        }
    }

    @MainActor private func render(_ client: IMKTextInput, status: String? = nil) {
        epoch &+= 1
        if let preedit = engine.preedit {
            marked = true
            let attributed = NSMutableAttributedString(string: preedit.text)
            let fullRange = NSRange(location: 0, length: preedit.text.utf16.count)
            if fullRange.length > 0 {
                if let attrs = mark(forStyle: Int(kTSMHiliteConvertedText), at: fullRange) as? [NSAttributedString.Key: Any] {
                    attributed.addAttributes(attrs, range: fullRange)
                } else {
                    attributed.addAttribute(.underlineStyle, value: NSUnderlineStyle.single.rawValue, range: fullRange)
                }
                if preedit.selection.length > 0, NSMaxRange(preedit.selection) <= fullRange.length {
                    if let selectedAttrs = mark(forStyle: Int(kTSMHiliteSelectedConvertedText), at: preedit.selection) as? [NSAttributedString.Key: Any] {
                        attributed.addAttributes(selectedAttrs, range: preedit.selection)
                    } else {
                        attributed.addAttribute(.underlineStyle, value: NSUnderlineStyle.thick.rawValue, range: preedit.selection)
                    }
                }
            }
            client.setMarkedText(attributed, selectionRange: preedit.selection, replacementRange: replacement)
        } else {
            replaceMarkedText(nil, client)
        }
        let text = engine.popupText()
        guard !text.isEmpty || status != nil else { return Self.panel.hide(for: self) }
        present(text, status: status, client)
    }

    @MainActor private func caretRect(_ client: IMKTextInput) -> NSRect {
        var rect = NSRect.zero
        for index in Set([0, max(0, (engine.preedit?.text.utf16.count ?? 0) - 1)]).sorted() {
            _ = client.attributes(forCharacterIndex: index, lineHeightRectangle: &rect)
            if rect.height > 0, rect.origin != .zero { break }
        }
        return rect
    }

    @MainActor private func present(_ text: String, status: String?, _ client: IMKTextInput,
                                    needsCaret: Bool = false) {
        var view = PopupViewParser.parse(text, horizontal: engine.horizontal)
        if let status { view.status = status }
        Self.panel.onSelectCandidate = { [weak self] index in
            guard let self, let client = self.client() else { return }
            self.apply(self.session.selectCandidate(index), client)
        }
        Self.panel.present(viewModel: view, for: self, needsCaret: needsCaret) { [weak self] in
            self?.caretRect(client) ?? .zero
        }
        if status != nil {
            let generation = epoch
            DispatchQueue.main.asyncAfter(deadline: .now() + 1.1) { [weak self] in
                guard let self, self.epoch == generation else { return }
                if self.engine.popupText().isEmpty { self.hide() }
                else if let current = self.client() { self.render(current) }
            }
        }
    }

    @MainActor private func launch(_ argument: String) {
        guard let url = JuLingPaths.launchExecutable(running: Bundle.main.executableURL) else { return }
        let task = Process()
        task.executableURL = url
        task.arguments = [argument]
        do { try task.run() }
        catch { NSAlert(error: error).runModal() }
    }

    override func menu() -> NSMenu! {
        var result: NSMenu?
        MainActor.assumeIsolated {
            let menu = NSMenu()
            // 系統每次更新組字都會重取選單，這裡不可讀檔；設定變更靠通知更新。
            menu.autoenablesItems = false
            func item(_ tag: Int, _ title: String, _ checked: Bool = false) {
                let entry = menu.addItem(withTitle: title, action: #selector(menuAction(_:)), keyEquivalent: "")
                entry.tag = tag
                entry.state = checked ? .on : .off
            }
            item(1, "簡體輸出　⌥⇧G", engine.simplified)
            item(5, "目前\(engine.widthLabel)標點　⇧空白鍵")
            item(4, "自動選字", engine.autoSelect)
            item(8, "中英混打", engine.mixedInput)
            item(9, "即時預測　⇥", engine.prediction)
            item(10, "橫排候選", engine.horizontal)
            item(11, "選字記憶", engine.memoryEnabled)
            item(3, "英文輸入　⇧", session.english)
            menu.addItem(.separator())
            item(2, "編輯話術庫…　⌃⇧;")
            item(6, "句翎設定…　引擎 v\(JuLingEngineClient.version)")
            item(7, "檢查更新…")
            menu.addItem(.separator())
            item(12, "清除選字記憶…")
            result = menu
        }
        return result
    }

    @MainActor @objc private func menuAction(_ sender: Any) {
        let entry = sender as? NSMenuItem ?? (sender as? NSDictionary)?[kIMKCommandMenuItemName] as? NSMenuItem
        guard let tag = entry?.tag, let client = client() else { return }
        switch tag {
        case 1:
            engine.toggleSimplified()
            return render(client, status: engine.simplified ? "簡體" : "繁體")
        case 2, 6, 7:
            finish(client)
            launch(tag == 2 ? "--phrases" : tag == 6 ? "--settings" : "--check-update")
            return
        case 3:
            replaceMarkedText(session.toggleLanguage().commit, client)
            return render(client, status: session.english ? "英" : "中")
        case 4: engine.toggleAutoSelect()
        case 5:
            engine.toggleWidth()
            return render(client, status: engine.widthLabel)
        case 8: engine.toggleMixedInput()
        case 9: engine.togglePrediction()
        case 10: engine.toggleHorizontal()
        case 11:
            let previous = engine.memoryEnabled
            engine.toggleMemory()
            if previous == engine.memoryEnabled {
                let alert = NSAlert()
                alert.messageText = "無法儲存「選字記憶」，設定沒有變更。"
                alert.runModal()
            }
        case 12:
            let alert = NSAlert()
            alert.messageText = "要清除選字記憶嗎？"
            alert.informativeText = "句翎記住的選字會全部刪除，無法復原。話術庫和其他設定不會變動。"
            alert.addButton(withTitle: "取消")
            alert.addButton(withTitle: "清除")
            guard alert.runModal() == .alertSecondButtonReturn else { return }
            do {
                try JuLingSettingsBackend().clearMemory()
                engine.refreshMode()
            } catch { NSAlert(error: error).runModal() }
        default: return
        }
        render(client)
    }
}
