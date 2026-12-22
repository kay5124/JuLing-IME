import CandidateUI
import Carbon
import Cocoa
import InputMethodKit
import JuLingCore
import JuLingModels

@objc(JuLingInputController)
final class JuLingInputController: IMKInputController {
    var secureInputChecker: () -> Bool = { IsSecureEventInputEnabled() }
    private let engine = JuLingEngineClient()
    private lazy var session = InputSessionCoordinator(engine: engine) { [weak self] in
        self?.secureInputChecker() ?? true
    }
    private var epoch: UInt64 = 0
    private var marked = false
    private var active = false
    private var observing = false
    private let replacement = NSRange(location: NSNotFound, length: 0)

    @MainActor private lazy var panel: CandidatePanelController = {
        let panel = CandidatePanelController()
        panel.onSelectCandidate = { [weak self] index in
            guard let self, self.active, let client = self.client() else { return }
            self.apply(self.session.selectCandidate(index), client)
        }
        return panel
    }()

    override func recognizedEvents(_ sender: Any!) -> Int {
        Int(NSEvent.EventTypeMask([.keyDown, .flagsChanged]).rawValue)
    }

    override func handle(_ event: NSEvent!, client sender: Any!) -> Bool {
        MainActor.assumeIsolated {
            guard !secureInputChecker(), let event, let client = textClient(sender) else {
                discard()
                return false
            }
            let result = session.handle(keyCode: event.keyCode, flags: event.modifierFlags,
                                        flagsChanged: event.type == .flagsChanged,
                                        repeating: event.type == .keyDown && event.isARepeat)
            apply(result, client)
            return result.handled
        }
    }

    override func activateServer(_ sender: Any!) {
        super.activateServer(sender)
        active = true
        if !observing {
            DistributedNotificationCenter.default().addObserver(
                self, selector: #selector(settingsChanged(_:)),
                name: JuLingPaths.preferencesChangedNotification, object: nil, suspensionBehavior: .coalesce
            )
            observing = true
        }
        if secureInputChecker() {
            MainActor.assumeIsolated { discard() }
        } else {
            engine.refreshMode()
        }
    }

    @objc private func settingsChanged(_ notification: Notification) {
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            guard !self.secureInputChecker() else { return self.discard() }
            self.engine.refreshMode()
            if self.active, let client = self.client(), self.marked || !self.engine.popupText().isEmpty {
                self.render(client)
            }
        }
    }

    override func commitComposition(_ sender: Any!) {
        MainActor.assumeIsolated {
            guard let client = textClient(sender) else { return discard() }
            finish(client)
        }
    }

    private func textClient(_ sender: Any!) -> IMKTextInput? {
        sender as? IMKTextInput ?? client()
    }

    override func deactivateServer(_ sender: Any!) {
        active = false
        commitComposition(sender)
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
        panel.hide()
    }

    @MainActor private func finish(_ client: IMKTextInput) {
        let result = session.finish()
        if result.discard || secureInputChecker() { return discard() }
        replaceMarkedText(result.commit, client)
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
        guard !result.discard, !secureInputChecker() else { return discard() }
        if result.launchPhrases {
            finish(client)
            launch("--phrases")
        } else if result.handled || result.status != nil || result.commit != nil {
            if let text = result.commit { replaceMarkedText(text, client) }
            render(client, status: result.status)
        }
    }

    @MainActor private func render(_ client: IMKTextInput, status: String? = nil) {
        guard !secureInputChecker() else { return discard() }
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
        guard !text.isEmpty || status != nil else { return panel.hide() }
        var rect = NSRect.zero
        _ = client.attributes(forCharacterIndex: 0, lineHeightRectangle: &rect)
        guard rect.origin.x.isFinite, rect.origin.y.isFinite, rect.size.height.isFinite,
              rect.size.width.isFinite, rect.size.height > 0, rect.origin != .zero,
              NSScreen.screens.contains(where: { $0.frame.contains(rect.origin) }) else { return panel.hide() }
        guard !secureInputChecker() else { return discard() }
        var view = PopupViewParser.parse(text, horizontal: engine.horizontal)
        if let status { view.status = status }
        panel.show(viewModel: view, anchorRect: rect)
        if status != nil {
            let generation = epoch
            DispatchQueue.main.asyncAfter(deadline: .now() + 1.1) { [weak self] in
                guard let self, self.epoch == generation else { return }
                guard !self.secureInputChecker() else { return self.discard() }
                if self.engine.popupText().isEmpty { self.hide() }
                else if let current = self.client() { self.render(current) }
            }
        }
    }

    @MainActor private func launch(_ argument: String) {
        guard !secureInputChecker(), let url = Bundle.main.executableURL else { return }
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
            menu.autoenablesItems = false
            let secure = secureInputChecker()
            if secure {
                discard()
                menu.addItem(withTitle: "目前為安全輸入模式，輸入法已暫停", action: nil, keyEquivalent: "").isEnabled = false
                menu.addItem(.separator())
            } else {
                engine.refreshMode()
            }
            func item(_ tag: Int, _ title: String, _ checked: Bool = false) {
                let entry = menu.addItem(withTitle: title, action: #selector(menuAction(_:)), keyEquivalent: "")
                entry.tag = tag
                entry.state = checked ? .on : .off
                entry.isEnabled = !secure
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
        guard !secureInputChecker() else { return discard() }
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
            let result = session.toggleLanguage()
            guard !result.discard, !secureInputChecker() else { return discard() }
            replaceMarkedText(result.commit, client)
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
            guard alert.runModal() == .alertSecondButtonReturn, !secureInputChecker() else { return }
            do {
                try JuLingSettingsBackend().clearMemory()
                engine.refreshMode()
            } catch { NSAlert(error: error).runModal() }
        default: return
        }
        render(client)
    }
}
