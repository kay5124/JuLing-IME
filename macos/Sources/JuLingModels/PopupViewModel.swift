import Foundation

public struct CandidateRow: Equatable, Sendable {
    public var selected: Bool
    public var number: String
    public var code: String
    public var title: String
    public var preview: String

    public init(
        selected: Bool = false,
        number: String = "",
        code: String = "",
        title: String = "",
        preview: String = ""
    ) {
        self.selected = selected
        self.number = number
        self.code = code
        self.title = title
        self.preview = preview
    }
}

public struct CandidateViewModel: Equatable, Sendable {
    public static let groupLength = 9
    public static let maxGroups = 3

    public var head: String
    public var hint: String
    public var status: String
    public var rows: [CandidateRow]
    public var note: String
    public var passive: Bool
    public var grid: Bool
    public var horizontal: Bool

    public init(
        head: String = "",
        hint: String = "",
        status: String = "",
        rows: [CandidateRow] = [],
        note: String = "",
        passive: Bool = false,
        grid: Bool = false,
        horizontal: Bool = false
    ) {
        self.head = head
        self.hint = hint
        self.status = status
        self.rows = rows
        self.note = note
        self.passive = passive
        self.grid = grid
        self.horizontal = horizontal
    }

    public var selectedGroup: Int? {
        guard let idx = rows.firstIndex(where: \.selected) else { return nil }
        return idx / Self.groupLength
    }

    public var isPhrases: Bool {
        hint == PopupViewParser.noPhrase || rows.contains(where: { !$0.code.isEmpty })
    }

    public var aside: String {
        if hint.isEmpty || status.isEmpty {
            return hint + status
        }
        return "\(hint)　\(status)"
    }

    public var isEmpty: Bool {
        head.isEmpty && hint.isEmpty && status.isEmpty && rows.isEmpty && note.isEmpty
    }
}

/// 與 Windows `native/src/popup/view.rs` 100% 同步的引擎輸出解析器。
public enum PopupViewParser {
    static let maxLines = 14
    static let maxChars = 96
    static let passivePrefix = "⇥ "
    static let gridMarker = "\u{1e}GRID"
    static let noPhrase = "找不到話術"

    public static func parse(
        _ text: String,
        status: String = "",
        horizontal: Bool = false
    ) -> CandidateViewModel {
        var view = CandidateViewModel(horizontal: horizontal)
        let lines = splitRustLines(text)
        var limit = maxLines

        for (index, rawLine) in lines.enumerated() {
            if index >= limit {
                break
            }
            if rawLine == gridMarker && view.rows.isEmpty {
                view.grid = true
                limit = maxLines + CandidateViewModel.groupLength * (CandidateViewModel.maxGroups - 1) + 1
                continue
            }
            let line = clean(rawLine)
            if line.hasPrefix(passivePrefix) {
                view.passive = true
                let title = String(line.dropFirst(passivePrefix.count)).trimmingCharacters(in: .whitespaces)
                view.rows.append(CandidateRow(title: title))
            } else if let row = parseRow(line, grid: view.grid) {
                view.rows.append(row)
            } else if index == 0 {
                (view.head, view.hint) = parseHead(line)
            } else {
                let trimmed = line.trimmingCharacters(in: .whitespaces)
                if !trimmed.isEmpty {
                    if !view.note.isEmpty {
                        view.note.append(" ")
                    }
                    view.note.append(trimmed)
                }
            }
        }

        if view.grid {
            let maxCount = CandidateViewModel.groupLength * CandidateViewModel.maxGroups
            if view.rows.count > maxCount {
                view.rows = Array(view.rows.prefix(maxCount))
            }
            let selectedGroup = view.selectedGroup
            for idx in view.rows.indices {
                if idx / CandidateViewModel.groupLength == selectedGroup {
                    view.rows[idx].number = String(idx % CandidateViewModel.groupLength + 1)
                } else {
                    view.rows[idx].number = ""
                }
            }
        }

        if !view.isPhrases {
            view.status = clean(status).trimmingCharacters(in: .whitespaces)
        }
        return view
    }

    private static func splitRustLines(_ text: String) -> [String] {
        guard !text.isEmpty else { return [] }
        var result: [String] = []
        var start = text.startIndex
        while start < text.endIndex {
            if let newline = text[start...].firstIndex(of: "\n") {
                var end = newline
                if end > start && text[text.index(before: end)] == "\r" {
                    end = text.index(before: end)
                }
                result.append(String(text[start..<end]))
                start = text.index(after: newline)
            } else {
                result.append(String(text[start..<text.endIndex]))
                break
            }
        }
        return result
    }

    private static func clean(_ line: String) -> String {
        var out = ""
        out.reserveCapacity(min(line.count, maxChars))
        var count = 0
        for scalar in line.unicodeScalars {
            if count >= maxChars { break }
            if scalar.properties.generalCategory == .control {
                out.append(" ")
            } else {
                out.unicodeScalars.append(scalar)
            }
            count += 1
        }
        return out
    }

    private static func parseRow(_ line: String, grid: Bool) -> CandidateRow? {
        let selected: Bool
        let rest: Substring
        if line.hasPrefix("▶ ") {
            selected = true
            rest = line.dropFirst(2)
        } else if line.hasPrefix("  ") {
            selected = false
            rest = line.dropFirst(2)
        } else {
            return nil
        }

        guard let dotRange = rest.range(of: ". ") else { return nil }
        let number = String(rest[..<dotRange.lowerBound])
        guard isAsciiDigits(number) else { return nil }
        let label = rest[dotRange.upperBound...]

        var code = ""
        var title = String(label)
        var preview = ""

        if !grid, let sepRange = label.range(of: " · ") {
            let candidateCode = String(label[..<sepRange.lowerBound])
            if isCode(candidateCode) {
                code = candidateCode
                let after = label[sepRange.upperBound...]
                if let previewRange = after.range(of: "  ") {
                    title = String(after[..<previewRange.lowerBound])
                    preview = String(after[previewRange.upperBound...])
                } else {
                    title = String(after)
                }
            }
        }

        return CandidateRow(
            selected: selected,
            number: number,
            code: code,
            title: title.trimmingCharacters(in: .whitespaces),
            preview: preview.trimmingCharacters(in: .whitespaces)
        )
    }

    private static func parseHead(_ line: String) -> (String, String) {
        if let range = line.range(of: "  ", options: .backwards) {
            let hint = String(line[range.upperBound...])
            if isPage(hint) || hint == noPhrase {
                let head = String(line[..<range.lowerBound]).trimmingCharacters(in: .whitespaces)
                return (head, hint)
            }
        }
        return (line.trimmingCharacters(in: .whitespaces), "")
    }

    private static func isAsciiDigits(_ text: String) -> Bool {
        !text.isEmpty && text.utf8.allSatisfy { $0 >= 48 && $0 <= 57 }
    }

    private static func isPage(_ text: String) -> Bool {
        guard let slash = text.firstIndex(of: "/") else { return false }
        let page = String(text[..<slash])
        let total = String(text[text.index(after: slash)...])
        return isAsciiDigits(page) && isAsciiDigits(total)
    }

    private static func isCode(_ text: String) -> Bool {
        !text.isEmpty && text.utf8.allSatisfy {
            ($0 >= 97 && $0 <= 122) || $0 == 95 || $0 == 45
        }
    }
}
