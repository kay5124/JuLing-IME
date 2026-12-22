import AppKit
import JuLingModels

/// 畫出整張候選卡片並處理滑鼠；不接受鍵盤焦點。
final class CandidateView: NSView {
    private(set) var viewModel = CandidateViewModel()
    private(set) var layoutResult: CandidateLayout?
    var onSelect: ((Int) -> Void)?
    /// 測試與截圖用；平常跟隨系統外觀。
    var paletteOverride: CandidatePalette? {
        didSet { needsDisplay = true }
    }

    var hovered: Int? {
        didSet { if hovered != oldValue { needsDisplay = true } }
    }
    var pressed: Int? {
        didSet { if pressed != oldValue { needsDisplay = true } }
    }

    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { false }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    func update(_ viewModel: CandidateViewModel, layout: CandidateLayout) {
        self.viewModel = viewModel
        layoutResult = layout
        hovered = nil
        pressed = nil
        setFrameSize(layout.size)
        needsDisplay = true
    }

    /// 展開時只有反白所在的欄／列能用數字鍵選字，所以只有那一組顯示編號。
    func displayedNumber(at row: Int) -> String {
        if viewModel.passive { return "" }
        if viewModel.grid, row / CandidateViewModel.groupLength != viewModel.selectedGroup { return "" }
        return viewModel.rows[row].number
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        needsDisplay = true
    }

    // MARK: 滑鼠

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(
            rect: .zero,
            options: [.mouseMoved, .mouseEnteredAndExited, .activeAlways, .inVisibleRect],
            owner: self
        ))
    }

    private func row(at event: NSEvent) -> Int? {
        layoutResult?.item(at: convert(event.locationInWindow, from: nil))?.row
    }

    override func mouseMoved(with event: NSEvent) { hovered = row(at: event) }
    override func mouseExited(with event: NSEvent) { hovered = nil }

    override func mouseDown(with event: NSEvent) { pressed = row(at: event) }

    override func mouseDragged(with event: NSEvent) {
        if row(at: event) != pressed { pressed = nil }
    }

    override func mouseUp(with event: NSEvent) {
        let target = pressed
        pressed = nil
        if let target, row(at: event) == target { onSelect?(target) }
    }

    // MARK: 輔助使用

    override func isAccessibilityElement() -> Bool { true }
    override func accessibilityRole() -> NSAccessibility.Role? { .list }
    override func accessibilityLabel() -> String? { "候選字" }

    override func accessibilityChildren() -> [Any]? {
        layoutResult?.items.map { item in
            let row = viewModel.rows[item.row]
            let texts = [displayedNumber(at: item.row), row.code, row.title, row.preview]
            let element = CandidateAccessibilityElement()
            element.onPress = { [weak self] in self?.onSelect?(item.row) }
            element.setAccessibilityParent(self)
            element.setAccessibilityRole(.button)
            element.setAccessibilityLabel(texts.filter { !$0.isEmpty }.joined(separator: " "))
            element.setAccessibilitySelected(row.selected)
            // 子元素座標以左下為原點。
            element.setAccessibilityFrameInParentSpace(CGRect(
                x: item.frame.minX,
                y: bounds.height - item.frame.maxY,
                width: item.frame.width,
                height: item.frame.height
            ))
            return element
        }
    }

    // MARK: 繪製

    override func draw(_ dirtyRect: NSRect) {
        guard let layout = layoutResult, let context = NSGraphicsContext.current?.cgContext else {
            return
        }
        let palette = paletteOverride ?? .system(for: effectiveAppearance)
        let ink = Ink(context: context, palette: palette, layout: layout)
        drawCard(ink)
        drawHead(ink)
        if viewModel.passive, let first = layout.items.first { drawTabKey(ink, beside: first) }
        for item in layout.items { drawItem(ink, item) }
        drawNote(ink)
    }

    private func drawCard(_ ink: Ink) {
        let radius = ink.layout.isStatusCapsule ? bounds.height / 2 : ink.d(10)
        let line = ink.palette.borderWidth
        ink.round(bounds, radius, ink.palette.border)
        ink.round(bounds.insetBy(dx: line, dy: line), radius - line, ink.palette.back)
    }

    private func drawHead(_ ink: Ink) {
        let (layout, palette) = (ink.layout, ink.palette)
        guard !layout.headLines.isEmpty else { return }
        let left = ink.d(CandidateLayout.pad + CandidateLayout.inset)
        let right = bounds.width - left
        let first = CGRect(
            x: left, y: ink.d(CandidateLayout.pad), width: right - left, height: layout.headLine
        )
        if let head = layout.phraseHead {
            var x = left
            let page = CandidateFonts.width(viewModel.aside, layout.fonts.small)
            let limit = right - (page > 0 ? page + ink.d(CandidateLayout.gap) : 0)
            if !head.filter.isEmpty {
                let badge = CandidateFonts.width(head.filter, layout.fonts.strong)
                    + ink.d(2 * CandidateLayout.badgePad)
                ink.badge(
                    head.filter,
                    CGRect(x: x, y: first.minY, width: min(badge, limit - x), height: first.height),
                    text: palette.accent, fill: palette.badge
                )
                x += badge + ink.d(8)
            }
            ink.text(
                head.text,
                head.isGuide ? layout.fonts.small : layout.fonts.main,
                head.isGuide ? palette.muted : palette.text,
                CGRect(x: x, y: first.minY, width: limit - x, height: first.height)
            )
        } else {
            for (index, line) in layout.headLines.enumerated() {
                ink.text(
                    line, layout.fonts.main, palette.text,
                    first.offsetBy(dx: 0, dy: CGFloat(index) * layout.headLine)
                )
            }
        }
        if !viewModel.head.isEmpty {
            ink.text(viewModel.aside, layout.fonts.small, palette.muted, first, align: .right)
        } else {
            ink.text(
                viewModel.aside, layout.fonts.small,
                layout.isStatusCapsule ? palette.text : palette.muted, first,
                align: layout.isStatusCapsule ? .center : .left
            )
        }
        if layout.rule > 0 {
            let y = first.minY + CGFloat(layout.headLines.count) * layout.headLine
                + (layout.rule / 2).rounded(.down)
            ink.round(CGRect(x: left, y: y, width: right - left, height: 1), 0, palette.border)
        }
    }

    private func drawTabKey(_ ink: Ink, beside item: CandidateLayout.Item) {
        let height = ink.d(18)
        let key = CGRect(
            x: ink.d(CandidateLayout.pad + 6), y: (item.frame.midY - height / 2).rounded(),
            width: ink.d(24), height: height
        )
        ink.round(key, ink.d(4), ink.palette.border)
        ink.round(key.insetBy(dx: 1, dy: 1), ink.d(3), ink.palette.badge)
        ink.text("⇥", ink.layout.fonts.digit, ink.palette.accent, key, align: .center)
    }

    private func drawItem(_ ink: Ink, _ item: CandidateLayout.Item) {
        let (layout, palette) = (ink.layout, ink.palette)
        let row = viewModel.rows[item.row]
        var (text, muted) = (palette.text, palette.muted)
        if row.selected {
            ink.round(item.frame, ink.d(6), palette.select)
            (text, muted) = (palette.onSelect, palette.onSelectMuted)
        } else if pressed == item.row {
            ink.round(item.frame, ink.d(6), palette.pressed)
        } else if hovered == item.row {
            ink.round(item.frame, ink.d(6), palette.hover)
        }

        let line = ink.d(CandidateLayout.line)
        let left = item.frame.minX + ink.d(CandidateLayout.inset)
        let right = item.frame.maxX - ink.d(CandidateLayout.inset)
        let top = item.frame.minY + (item.frame.height - CGFloat(item.lines.count) * line) / 2
        func cell(_ index: Int, _ x: CGFloat, _ width: CGFloat) -> CGRect {
            CGRect(x: x, y: top + CGFloat(index) * line, width: min(width, right - x), height: line)
        }

        ink.text(displayedNumber(at: item.row), layout.fonts.digit, muted, cell(0, left, layout.number))
        let codeX = left + layout.number
        if !row.code.isEmpty {
            let badge = CandidateFonts.width(row.code, layout.fonts.strong)
                + ink.d(2 * CandidateLayout.badgePad)
            ink.badge(
                row.code,
                cell(0, codeX, min(badge, layout.code - ink.d(CandidateLayout.gap))),
                text: row.selected ? palette.select : palette.accent,
                fill: row.selected ? palette.onSelect : palette.badge
            )
        }
        let titleX = codeX + layout.code
        let titleWidth = layout.preview > 0 ? layout.title : right - titleX
        for (index, content) in item.lines.enumerated() {
            ink.text(content, layout.fonts.main, text, cell(index, titleX, titleWidth))
        }
        let previewX = titleX + layout.title + ink.d(CandidateLayout.gap)
        ink.text(row.preview, layout.fonts.small, muted, cell(0, previewX, right - previewX))
    }

    private func drawNote(_ ink: Ink) {
        let layout = ink.layout
        guard !layout.noteLines.isEmpty else { return }
        let line = ink.d(CandidateLayout.line)
        let left = ink.d(CandidateLayout.pad + CandidateLayout.inset)
        var y = layout.rowsTop + layout.rowsHeight
        let color = CandidatePalette.color(ink.palette.accent)
        let symbol = NSImage(systemSymbolName: "exclamationmark.circle", accessibilityDescription: nil)?
            .withSymbolConfiguration(
                .init(pointSize: 13 * layout.scale, weight: .medium)
                    .applying(.init(paletteColors: [color]))
            )
        if let symbol {
            symbol.draw(in: CGRect(
                x: left, y: (y + (line - symbol.size.height) / 2).rounded(),
                width: symbol.size.width, height: symbol.size.height
            ), from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
        }
        let x = left + ink.d(CandidateLayout.noteIcon)
        for text in layout.noteLines {
            ink.text(
                text, layout.fonts.small, ink.palette.accent,
                CGRect(x: x, y: y, width: bounds.width - left - x, height: line)
            )
            y += line
        }
    }
}

private final class CandidateAccessibilityElement: NSAccessibilityElement {
    var onPress: (() -> Void)?

    override func accessibilityPerformPress() -> Bool {
        onPress?()
        return onPress != nil
    }
}

/// 在 Y 向下的畫布上畫圓角色塊與單行文字。
private struct Ink {
    enum Align { case left, center, right }

    let context: CGContext
    let palette: CandidatePalette
    let layout: CandidateLayout

    func d(_ value: CGFloat) -> CGFloat { layout.points(value) }

    func round(_ rect: CGRect, _ radius: CGFloat, _ color: UInt32) {
        CandidatePalette.color(color).setFill()
        let radius = max(0, min(radius, rect.height / 2, rect.width / 2))
        NSBezierPath(roundedRect: rect, xRadius: radius, yRadius: radius).fill()
    }

    func badge(_ text: String, _ rect: CGRect, text color: UInt32, fill: UInt32) {
        let height = d(20)
        let area = CGRect(
            x: rect.minX, y: (rect.midY - height / 2).rounded(), width: rect.width, height: height
        )
        round(area, d(5), fill)
        self.text(
            text, layout.fonts.strong, color,
            area.insetBy(dx: d(CandidateLayout.badgePad), dy: 0), align: .center
        )
    }

    /// 用固定基線畫，候選字換成後備字型時同一列也不會上下跳。
    func text(
        _ text: String, _ font: NSFont, _ color: UInt32, _ rect: CGRect, align: Align = .left
    ) {
        guard !text.isEmpty, rect.width > 0 else { return }
        let attributes: [NSAttributedString.Key: Any] = [
            .font: font, .foregroundColor: CandidatePalette.color(color),
        ]
        var line = CTLineCreateWithAttributedString(
            NSAttributedString(string: text, attributes: attributes)
        )
        var width = CTLineGetTypographicBounds(line, nil, nil, nil)
        if width > rect.width + 0.5 {
            let ellipsis = CTLineCreateWithAttributedString(
                NSAttributedString(string: "…", attributes: attributes)
            )
            guard let short = CTLineCreateTruncatedLine(line, rect.width, .end, ellipsis) else { return }
            line = short
            width = CTLineGetTypographicBounds(line, nil, nil, nil)
        }
        let x: CGFloat
        switch align {
        case .left: x = rect.minX
        case .center: x = rect.midX - width / 2
        case .right: x = rect.maxX - width
        }
        context.saveGState()
        context.textMatrix = CGAffineTransform(scaleX: 1, y: -1)
        context.textPosition = CGPoint(x: x, y: rect.midY + (font.ascender + font.descender) / 2)
        CTLineDraw(line, context)
        context.restoreGState()
    }
}
