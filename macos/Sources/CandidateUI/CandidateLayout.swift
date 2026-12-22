import AppKit
import JuLingModels

struct CandidateFonts {
    let main: NSFont
    let small: NSFont
    let strong: NSFont
    let digit: NSFont

    init(scale: CGFloat) {
        // 指定繁體字型，系統語言不是繁中時才不會換成其他地區的字形。
        func han(_ size: CGFloat, _ name: String, _ weight: NSFont.Weight) -> NSFont {
            NSFont(name: name, size: size * scale)
                ?? .systemFont(ofSize: size * scale, weight: weight)
        }
        main = han(17, "PingFangTC-Regular", .regular)
        small = han(13, "PingFangTC-Regular", .regular)
        strong = han(13, "PingFangTC-Semibold", .semibold)
        digit = .monospacedDigitSystemFont(ofSize: 13 * scale, weight: .semibold)
    }

    static func width(_ text: String, _ font: NSFont) -> CGFloat {
        guard !text.isEmpty else { return 0 }
        let line = CTLineCreateWithAttributedString(
            NSAttributedString(string: text, attributes: [.font: font])
        )
        return CTLineGetTypographicBounds(line, nil, nil, nil).rounded(.up)
    }
}

/// 話術清單的標題列：分類提示、查詢字與操作說明分開呈現。
struct PhraseHead: Equatable {
    /// 例如「← 全部 →」；沒有分類時為空。
    var filter: String
    var text: String
    var isGuide: Bool

    init(_ head: String) {
        var rest = Substring(head)
        filter = ""
        if head.hasPrefix("← "), let end = head.range(of: " →") {
            filter = String(head[..<end.upperBound])
            rest = head[end.upperBound...]
        }
        text = rest.trimmingCharacters(in: .whitespaces)
        isGuide = text.contains("Enter 填入") || text == "輸入標題注音"
    }
}

/// 候選窗版面，規則與 `native/src/popup/render/layout.rs` 相同；座標原點在卡片左上角、Y 向下。
struct CandidateLayout {
    struct Item: Equatable {
        /// 在 `CandidateViewModel.rows` 的位置；展開後放不下全部欄時不會從 0 開始。
        var row: Int
        var frame: CGRect
        var lines: [String]
    }

    static let pad: CGFloat = 6
    static let inset: CGFloat = 10
    static let gap: CGFloat = 12
    static let numberWidth: CGFloat = 22
    static let line: CGFloat = 26
    static let statusLine: CGFloat = 20
    static let rowPad: CGFloat = 6
    static let passivePad: CGFloat = 2
    static let passiveLead: CGFloat = 30
    static let numberGap: CGFloat = 6
    static let ruleHeight: CGFloat = 9
    static let badgePad: CGFloat = 6
    static let noteIcon: CGFloat = 20
    static let minWidth: CGFloat = 168
    static let maxWidth: CGFloat = 640
    static let maxCode: CGFloat = 140
    static let maxTitle: CGFloat = 200
    static let minGridText: CGFloat = 72
    static let maxHeadLines = 3
    static let minScale: CGFloat = 0.5

    let scale: CGFloat
    let fonts: CandidateFonts
    let phraseHead: PhraseHead?
    let headLines: [String]
    let headLine: CGFloat
    let rule: CGFloat
    let items: [Item]
    let noteLines: [String]
    let number: CGFloat
    let code: CGFloat
    let title: CGFloat
    let preview: CGFloat
    let rowsTop: CGFloat
    let rowsHeight: CGFloat
    let size: CGSize
    /// 並排顯示的組數（直排的欄、橫排的列）。
    let groups: Int
    let isStatusCapsule: Bool
    /// 多組排列有折行或少放了組，加寬或減少組數可能改善。
    private let cramped: Bool

    /// 工作區裝不下時先放寬、再減少組數、最後縮小，不切掉候選。
    static func fitting(_ view: CandidateViewModel, in limit: CGSize) -> CandidateLayout {
        var scale: CGFloat = 1
        var width = min(maxWidth, limit.width)
        var groups = CandidateViewModel.maxGroups
        while true {
            let layout = CandidateLayout(view, scale: scale, maxWidth: width, groups: groups)
            if layout.cramped, width < limit.width {
                width = limit.width
                continue
            }
            let canDropGroup = layout.cramped && layout.groups > 1
            let height = layout.size.height
            if height <= limit.height || (scale <= minScale && !canDropGroup) {
                return layout
            }
            if width < limit.width {
                width = limit.width
            } else if canDropGroup {
                groups = layout.groups - 1
            } else {
                groups = CandidateViewModel.maxGroups
                // 縮小後折行也會變少，每次只縮一點以免縮過頭。
                let target = max(scale * limit.height / height, scale * 0.875)
                scale = max(minScale, min(target, scale - 0.02))
            }
        }
    }

    init(_ view: CandidateViewModel, scale: CGFloat, maxWidth: CGFloat, groups: Int) {
        let fonts = CandidateFonts(scale: scale)
        func d(_ value: CGFloat) -> CGFloat { (value * scale).rounded() }
        func widest(_ font: NSFont, _ texts: [String]) -> CGFloat {
            texts.map { CandidateFonts.width($0, font) }.max() ?? 0
        }
        func spaced(_ width: CGFloat) -> CGFloat { width > 0 ? width + d(Self.gap) : 0 }

        let phrases = view.isPhrases
        let multiple = view.grid && !view.rows.isEmpty
        let horizontal = view.horizontal && !phrases
        let inner = maxWidth - 2 * d(Self.pad)
        let content = max(1, inner - 2 * d(Self.inset))
        let onlyStatus = view.head.isEmpty && view.rows.isEmpty

        var aside = CandidateFonts.width(view.aside, fonts.small)
        if !view.head.isEmpty { aside = spaced(aside) }
        let headLine = d(view.head.isEmpty ? Self.statusLine : Self.line)

        var phraseHead: PhraseHead?
        var headLines: [String] = []
        var headWidth: CGFloat = 0
        if phrases, !view.head.isEmpty {
            let head = PhraseHead(view.head)
            phraseHead = head
            headLines = [view.head]
            if !head.filter.isEmpty {
                headWidth += CandidateFonts.width(head.filter, fonts.strong) + d(2 * Self.badgePad + 8)
            }
            headWidth += CandidateFonts.width(head.text, head.isGuide ? fonts.small : fonts.main)
        } else if !view.head.isEmpty || !view.aside.isEmpty {
            headLines = Self.wrapHead(view.head, fonts.main, max(1, content - aside))
            headWidth = widest(fonts.main, headLines)
        }

        let noteLines = view.note.isEmpty
            ? [] : Self.wrap(view.note, fonts.small, max(1, content - d(Self.noteIcon)))

        let preview = spaced(widest(fonts.small, view.rows.map(\.preview)))
        var code = widest(fonts.strong, view.rows.map(\.code))
        if code > 0 { code = min(code, d(Self.maxCode)) + d(2 * Self.badgePad + Self.gap) }
        var title = widest(fonts.main, view.rows.map(\.title))
        if preview > 0 { title = min(title, d(Self.maxTitle)) }

        let number: CGFloat
        if view.passive {
            number = 0
        } else if horizontal, multiple {
            // 只有反白那組有編號，寬度不能隨那組的字數改變。
            number = widest(fonts.digit, (1...CandidateViewModel.groupLength).map(String.init))
                + d(Self.numberGap)
        } else if horizontal {
            number = widest(fonts.digit, view.rows.map(\.number)) + d(Self.numberGap)
        } else {
            number = d(Self.numberWidth)
        }
        // 自動預測每一列都讓出 ⇥ 的位置，文字才會對齊。
        let lead = view.passive ? d(Self.passiveLead) : 0
        let rowPad = d(view.passive ? Self.passivePad : Self.rowPad)

        var items: [Item] = []
        var grid: Grid?
        if multiple {
            let arrange = horizontal ? Grid.across : Grid.down
            let made = arrange(
                view, fonts.main, scale, inner, 2 * d(Self.inset) + number, groups
            )
            items = made.items
            grid = made
        } else {
            var x = lead
            var y: CGFloat = 0
            var bottom: CGFloat = 0
            for (index, row) in view.rows.enumerated() {
                let lines: [String]
                let text: CGFloat
                if phrases {
                    lines = [row.title]
                    text = code + title + preview
                } else {
                    lines = Self.wrap(row.title, fonts.main, max(1, content - lead - number))
                    text = widest(fonts.main, lines)
                }
                let width = 2 * d(Self.inset) + number + text
                if !horizontal || (x > lead && x + width > inner) {
                    (x, y) = (lead, bottom)
                }
                let frame = CGRect(
                    x: x, y: y, width: width, height: CGFloat(lines.count) * d(Self.line) + rowPad
                )
                items.append(Item(row: index, frame: frame, lines: lines))
                x = frame.maxX
                bottom = max(bottom, frame.maxY)
            }
        }
        let used = items.map(\.frame.maxX).max() ?? 0
        let rowsHeight = items.map(\.frame.maxY).max() ?? 0

        let noteWidth = noteLines.isEmpty ? 0 : widest(fonts.small, noteLines) + d(Self.noteIcon)
        let texts = max(headWidth + aside, noteWidth)
        let least = view.passive || onlyStatus || (horizontal && !items.isEmpty) ? 0 : d(Self.minWidth)
        let width = min(
            max(max(used, texts + 2 * d(Self.inset)) + 2 * d(Self.pad), least), maxWidth
        )
        if !horizontal {
            let edge = width - 2 * d(Self.pad)
            if let grid {
                let extra = edge - used
                for index in items.indices {
                    let column = CGFloat(items[index].row / CandidateViewModel.groupLength - grid.first)
                    let left = (extra * column / CGFloat(grid.groups)).rounded()
                    let right = (extra * (column + 1) / CGFloat(grid.groups)).rounded()
                    items[index].frame.origin.x += left
                    items[index].frame.size.width += right - left
                }
            } else {
                for index in items.indices {
                    items[index].frame.size.width = edge - items[index].frame.minX
                }
            }
        }

        let rule = view.head.isEmpty || items.isEmpty ? 0 : d(Self.ruleHeight)
        let headHeight = CGFloat(headLines.count) * headLine
        let rowsTop = d(Self.pad) + headHeight + rule
        for index in items.indices {
            items[index].frame.origin.x += d(Self.pad)
            items[index].frame.origin.y += rowsTop
        }

        self.scale = scale
        self.fonts = fonts
        self.phraseHead = phraseHead
        self.headLines = headLines
        self.headLine = headLine
        self.rule = rule
        self.items = items
        self.noteLines = noteLines
        self.number = number
        self.code = code
        self.title = title
        self.preview = preview
        self.rowsTop = rowsTop
        self.rowsHeight = rowsHeight
        self.groups = grid?.groups ?? 1
        self.cramped = grid?.cramped ?? false
        isStatusCapsule = onlyStatus && view.note.isEmpty && !view.aside.isEmpty
        size = CGSize(
            width: width,
            height: rowsTop + rowsHeight + CGFloat(noteLines.count) * d(Self.line) + d(Self.pad)
        )
    }

    func points(_ value: CGFloat) -> CGFloat { (value * scale).rounded() }

    func item(at point: CGPoint) -> Item? {
        items.first { $0.frame.contains(point) }
    }

    /// 逐字折行，不省略任何字。
    static func wrap(_ text: String, _ font: NSFont, _ width: CGFloat) -> [String] {
        if CandidateFonts.width(text, font) <= width { return [text] }
        var lines = [""]
        for character in text {
            let extended = lines[lines.count - 1] + String(character)
            if extended.count > 1, CandidateFonts.width(extended, font) > width {
                lines.append(String(character))
            } else {
                lines[lines.count - 1] = extended
            }
        }
        return lines
    }

    /// 組字超過行數上限則保留尾端，讓剛打的字一定看得到。
    static func wrapHead(_ text: String, _ font: NSFont, _ width: CGFloat) -> [String] {
        var lines = wrap(text, font, width)
        if lines.count > maxHeadLines {
            lines.removeFirst(lines.count - maxHeadLines)
            lines[0] = "…" + lines[0].dropFirst()
        }
        return lines
    }
}

private struct Grid {
    var items: [CandidateLayout.Item]
    var first: Int
    var groups: Int
    var cramped: Bool

    private static let length = CandidateViewModel.groupLength

    /// 每組一列，各列同一個位置對齊；放不下整組時，每組折成幾行，順序不變。
    static func across(
        _ view: CandidateViewModel, _ font: NSFont, _ scale: CGFloat,
        _ inner: CGFloat, _ frame: CGFloat, _ groups: Int
    ) -> Grid {
        let natural = view.rows.map { CandidateFonts.width($0.title, font) }
        let longest = min(natural.count, length)
        var folds = 1
        var widths: [CGFloat]
        var cap: CGFloat?
        // 欄寬取自所有組，反白移到別組時才不會變動。
        while true {
            widths = Array(repeating: 0, count: (longest + folds - 1) / folds)
            for (index, width) in natural.enumerated() {
                let column = index % length % widths.count
                widths[column] = max(widths[column], width)
            }
            cap = widestColumn(widths, inner - CGFloat(widths.count) * frame)
            guard let cap, widths.count > 1, cap < CandidateLayout.minGridText * scale else { break }
            folds += 1
        }

        let total = (natural.count + length - 1) / length
        let shown = min(max(groups, 1), total)
        let first = max(0, (view.selectedGroup ?? 0) + 1 - shown)
        let limit = max(cap ?? .greatestFiniteMagnitude, 1)
        var items: [CandidateLayout.Item] = []
        var top: CGFloat = 0
        for group in first..<first + shown {
            let end = min((group + 1) * length, natural.count)
            for start in stride(from: group * length, to: end, by: widths.count) {
                let rows = start..<min(start + widths.count, end)
                let wrapped = rows.map { CandidateLayout.wrap(view.rows[$0].title, font, limit) }
                let height = rowHeight(wrapped.map(\.count).max() ?? 1, scale)
                var left: CGFloat = 0
                for (column, row) in rows.enumerated() {
                    let width = frame + min(widths[column], limit)
                    items.append(.init(
                        row: row,
                        frame: CGRect(x: left, y: top, width: width, height: height),
                        lines: wrapped[column]
                    ))
                    left += width
                }
                top += height
            }
        }
        return Grid(
            items: items, first: first, groups: shown,
            cramped: shown < total || folds > 1 || cap != nil
        )
    }

    /// 每組一欄。
    static func down(
        _ view: CandidateViewModel, _ font: NSFont, _ scale: CGFloat,
        _ inner: CGFloat, _ frame: CGFloat, _ groups: Int
    ) -> Grid {
        let count = view.rows.count
        let total = (count + length - 1) / length
        let natural = (0..<total).map { group in
            view.rows[group * length..<min((group + 1) * length, count)]
                .map { CandidateFonts.width($0.title, font) }.max() ?? 0
        }
        let selected = view.selectedGroup ?? 0
        var columns = min(max(groups, 1), total)
        var first = 0
        var cap: CGFloat?
        while true {
            first = max(0, selected + 1 - columns)
            cap = widestColumn(
                Array(natural[first..<first + columns]), inner - CGFloat(columns) * frame
            )
            guard let cap, columns > 1, cap < CandidateLayout.minGridText * scale else { break }
            columns -= 1
        }

        let limit = max(cap ?? .greatestFiniteMagnitude, 1)
        var items: [CandidateLayout.Item] = []
        var left: CGFloat = 0
        for column in first..<first + columns {
            let width = frame + min(natural[column], limit)
            for row in column * length..<min((column + 1) * length, count) {
                items.append(.init(
                    row: row,
                    frame: CGRect(x: left, y: 0, width: width, height: 0),
                    lines: CandidateLayout.wrap(view.rows[row].title, font, limit)
                ))
            }
            left += width
        }
        var top: CGFloat = 0
        for row in 0..<min(length, items.count) {
            let beside = stride(from: row, to: items.count, by: length)
            let height = rowHeight(beside.map { items[$0].lines.count }.max() ?? 1, scale)
            for index in beside {
                items[index].frame.origin.y = top
                items[index].frame.size.height = height
            }
            top += height
        }
        return Grid(
            items: items, first: first, groups: columns, cramped: columns < total || cap != nil
        )
    }

    private static func rowHeight(_ lines: Int, _ scale: CGFloat) -> CGFloat {
        CGFloat(lines) * (CandidateLayout.line * scale).rounded()
            + (CandidateLayout.rowPad * scale).rounded()
    }

    /// 較窄的欄先拿足所需寬度，剩下的由較寬的欄平分；全部放得下時回傳 `nil`。
    private static func widestColumn(_ widths: [CGFloat], _ room: CGFloat) -> CGFloat? {
        var room = room
        for (index, width) in widths.sorted().enumerated() {
            let share = (room / CGFloat(widths.count - index)).rounded(.down)
            if width > share { return share }
            room -= width
        }
        return nil
    }
}
