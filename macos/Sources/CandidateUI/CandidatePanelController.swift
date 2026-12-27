import AppKit
import JuLingModels

/// 永遠不成為 key／main 的浮動面板；點它不會搶走正在打字的程式的焦點。
final class CandidatePanel: NSPanel {
    override var canBecomeKey: Bool { false }
    override var canBecomeMain: Bool { false }

    init(contentView view: NSView) {
        super.init(
            contentRect: CGRect(x: 0, y: 0, width: 1, height: 1),
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: true
        )
        isFloatingPanel = true
        level = NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.popUpMenuWindow)))
        collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary, .ignoresCycle]
        // NSPanel 預設會在程式失焦時隱藏，而輸入法行程永遠不是前景程式。
        hidesOnDeactivate = false
        becomesKeyOnlyIfNeeded = true
        ignoresMouseEvents = false
        acceptsMouseMovedEvents = true
        isReleasedWhenClosed = false
        isOpaque = false
        backgroundColor = .clear
        hasShadow = true
        animationBehavior = .none
        contentView = view
    }
}

/// 非啟動浮動候選窗。
@MainActor
public final class CandidatePanelController: CandidateWindowPresenting {
    /// 使用者點了某個候選；參數是它在 `CandidateViewModel.rows` 的位置（從 0 起算，展開時跨欄／列連續）。
    public var onSelectCandidate: ((Int) -> Void)?

    struct Environment {
        var screens: @MainActor () -> [CandidateScreen]
        var mouseLocation: @MainActor () -> CGPoint
        var orderFront: @MainActor (NSPanel) -> Void
        var after: @MainActor (TimeInterval, @escaping @MainActor () -> Void) -> Void = { delay, action in
            DispatchQueue.main.asyncAfter(deadline: .now() + delay) {
                MainActor.assumeIsolated { action() }
            }
        }

        static let live = Environment(
            screens: {
                NSScreen.screens.map { CandidateScreen(frame: $0.frame, visibleFrame: $0.visibleFrame) }
            },
            mouseLocation: { NSEvent.mouseLocation },
            orderFront: { $0.orderFrontRegardless() }
        )
    }

    let view = CandidateView(frame: .zero)
    private(set) var panel: CandidatePanel
    private(set) var isPresented = false
    private let environment: Environment
    /// 這次顯示期間使用的位置，可能是滑鼠旁。
    private var lastAnchor: CGRect?
    /// 程式真的回報過的游標位置；收起候選窗後仍保留，直到離開輸入框。
    private var knownCaret: CGRect?
    private weak var owner: AnyObject?
    private var request: UInt64 = 0
    private var contrastObserver: NSObjectProtocol?

    /// 程式忙碌時，剛送出組字的瞬間常還查不到游標，隔一下再問。
    static let caretRetryDelays: [TimeInterval] = [0.03, 0.1]

    public convenience init() {
        self.init(environment: .live)
    }

    init(environment: Environment) {
        self.environment = environment
        panel = CandidatePanel(contentView: view)
        view.onSelect = { [weak self] index in self?.onSelectCandidate?(index) }
        contrastObserver = NSWorkspace.shared.notificationCenter.addObserver(
            forName: NSWorkspace.accessibilityDisplayOptionsDidChangeNotification,
            object: nil,
            queue: .main
        ) { [weak view] _ in
            MainActor.assumeIsolated { view?.needsDisplay = true }
        }
    }

    deinit {
        if let contrastObserver {
            NSWorkspace.shared.notificationCenter.removeObserver(contrastObserver)
        }
    }

    /// 多個輸入框共用同一個候選窗，最後要求顯示的輸入框擁有它。
    /// `needsCaret` 為真時，查不到游標就不顯示，不退到滑鼠旁。
    public func present(
        viewModel: CandidateViewModel, for owner: AnyObject, needsCaret: Bool = false,
        caret: @escaping @MainActor () -> CGRect
    ) {
        if self.owner !== owner {
            hide()
            knownCaret = nil
            self.owner = owner
        }
        request &+= 1
        place(viewModel, request: request, attempt: 0, needsCaret: needsCaret, caret: caret)
    }

    private func place(
        _ viewModel: CandidateViewModel, request: UInt64, attempt: Int, needsCaret: Bool,
        caret: @escaping @MainActor () -> CGRect
    ) {
        let rect = caret()
        let usable = CandidateWindowPositioner.isUsable(rect, in: environment.screens())
        let retries = Self.caretRetryDelays
        if usable { knownCaret = rect }
        if usable || (!needsCaret && (knownCaret != nil || isPresented || attempt == retries.count)) {
            show(viewModel: viewModel, anchorRect: knownCaret ?? .zero)
        }
        guard !usable, attempt < retries.count else { return }
        environment.after(retries[attempt]) { [weak self] in
            guard let self, self.request == request else { return }
            self.place(viewModel, request: request, attempt: attempt + 1, needsCaret: needsCaret, caret: caret)
        }
    }

    /// 只有擁有者能收起候選窗，晚到的舊輸入框不會關掉新輸入框的候選。
    public func hide(for owner: AnyObject) {
        guard self.owner === owner else { return }
        hide()
    }

    public func leave(_ owner: AnyObject) {
        guard self.owner === owner else { return }
        hide()
        knownCaret = nil
        self.owner = nil
    }

    public func show(viewModel: CandidateViewModel, anchorRect: CGRect) {
        guard !viewModel.isEmpty else {
            hide()
            return
        }
        let screens = environment.screens()
        let anchor = resolvedAnchor(anchorRect, in: screens)
        guard let screen = CandidateWindowPositioner.screen(for: anchor, in: screens) else {
            hide()
            return
        }
        lastAnchor = anchor

        let layout = CandidateLayout.fitting(viewModel, in: screen.visibleFrame.size)
        let origin = CandidateWindowPositioner.origin(
            anchorRect: anchor, windowSize: layout.size, visibleFrame: screen.visibleFrame
        )
        if !isPresented { replacePanel() }
        view.update(viewModel, layout: layout)
        // 先定位再顯示，否則第一個畫面會出現在舊位置。
        panel.setFrame(
            CGRect(
                x: origin.x.rounded(), y: origin.y.rounded(),
                width: layout.size.width, height: layout.size.height
            ),
            display: true
        )
        panel.invalidateShadow()
        isPresented = true
        environment.orderFront(panel)
    }

    public func hide() {
        request &+= 1
        isPresented = false
        lastAnchor = nil
        panel.orderOut(nil)
    }

    /// 螢幕睡醒或重接後，系統可能把隱藏中的面板移出全螢幕空間，之後再顯示或重設
    /// `collectionBehavior` 都回不去，全螢幕的程式就看不到候選；只有新面板會重新加入所有空間。
    private func replacePanel() {
        let old = panel
        panel = CandidatePanel(contentView: view)
        old.close()
    }

    private func resolvedAnchor(_ anchor: CGRect, in screens: [CandidateScreen]) -> CGRect {
        if CandidateWindowPositioner.isUsable(anchor, in: screens) { return anchor }
        return lastAnchor ?? CGRect(origin: environment.mouseLocation(), size: CGSize(width: 1, height: 1))
    }
}
