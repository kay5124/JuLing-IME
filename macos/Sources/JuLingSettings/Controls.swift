import SwiftUI

struct BrandButtonStyle: ButtonStyle {
    enum Kind { case primary, secondary, destructive, plain, plainDestructive }

    var kind: Kind = .secondary

    func makeBody(configuration: Configuration) -> some View {
        Face(kind: kind, configuration: configuration)
    }

    private struct Face: View {
        let kind: Kind
        let configuration: ButtonStyleConfiguration
        @Environment(\.isEnabled) private var isEnabled
        @State private var isHovered = false

        var body: some View {
            configuration.label
                .font(Theme.body.weight(kind == .primary ? .semibold : .regular))
                .lineLimit(1)
                .foregroundStyle(foreground)
                .padding(.horizontal, isPlain ? 8 : 12)
                .frame(minHeight: 28)
                .background(background, in: shape)
                .overlay { if !isPlain, kind != .primary { shape.strokeBorder(outline) } }
                .offset(y: configuration.isPressed ? 0.5 : 0)
                .opacity(isEnabled ? 1 : 0.45)
                .contentShape(shape)
                .onHover { isHovered = $0 && isEnabled }
        }

        private var shape: RoundedRectangle {
            RoundedRectangle(cornerRadius: Theme.fieldRadius, style: .continuous)
        }
        private var isPlain: Bool { kind == .plain || kind == .plainDestructive }

        private var foreground: Color {
            switch kind {
            case .primary: return Theme.onFill
            case .secondary: return Theme.text
            case .plain: return Theme.accent
            case .destructive, .plainDestructive: return Theme.danger
            }
        }

        private var outline: Color {
            if kind == .destructive { return Theme.danger.opacity(0.6) }
            return isHovered ? Theme.edge : Theme.border
        }

        private var background: Color {
            if kind == .primary {
                if configuration.isPressed { return Theme.fillPressed }
                return isHovered ? Theme.fillHot : Theme.fill
            }
            if configuration.isPressed { return Theme.rowPressed }
            if isHovered { return kind == .destructive ? Theme.alert : Theme.rowHot }
            return isPlain ? .clear : Theme.field
        }
    }
}

/// 系統勾選框在暖色底上幾乎看不見，改用同一套配色；輔助使用仍當成標準勾選框。
struct BrandCheckboxStyle: ToggleStyle {
    func makeBody(configuration: Configuration) -> some View {
        Face(configuration: configuration)
            .accessibilityRepresentation {
                Toggle(isOn: configuration.$isOn) { configuration.label }.toggleStyle(.checkbox)
            }
    }

    private struct Face: View {
        let configuration: ToggleStyleConfiguration
        @State private var isHovered = false

        var body: some View {
            let shape = RoundedRectangle(cornerRadius: 4, style: .continuous)
            Button { configuration.isOn.toggle() } label: {
                HStack(spacing: 8) {
                    shape
                        .fill(configuration.isOn ? Theme.fill : Theme.field)
                        .overlay {
                            shape.strokeBorder(
                                configuration.isOn || isHovered ? Theme.accent : Theme.edge
                            )
                        }
                        .overlay {
                            if configuration.isOn {
                                Image(systemName: "checkmark")
                                    .font(.system(size: 10, weight: .bold))
                                    .foregroundStyle(Theme.onFill)
                            }
                        }
                        .frame(width: 16, height: 16)
                    configuration.label
                }
                .padding(.vertical, 4)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .onHover { isHovered = $0 }
        }
    }
}

/// 系統開關在視窗非使用中時開和關都是灰色，改用同一套配色；輔助使用仍當成標準開關。
struct BrandSwitchStyle: ToggleStyle {
    func makeBody(configuration: Configuration) -> some View {
        Face(configuration: configuration)
            .accessibilityRepresentation {
                Toggle(isOn: configuration.$isOn) { configuration.label }.toggleStyle(.switch)
            }
    }

    private struct Face: View {
        let configuration: ToggleStyleConfiguration
        @Environment(\.accessibilityReduceMotion) private var reducesMotion
        @State private var isHovered = false

        var body: some View {
            Button { configuration.isOn.toggle() } label: {
                HStack(spacing: 16) {
                    configuration.label
                    Capsule(style: .circular)
                        .fill(configuration.isOn ? Theme.accent : Theme.edge)
                        .overlay { Capsule(style: .circular).fill(track).padding(1) }
                        .overlay(alignment: configuration.isOn ? .trailing : .leading) {
                            Circle()
                                .fill(configuration.isOn ? Theme.onFill : Theme.edge)
                                .padding(4)
                        }
                        .frame(width: 38, height: 22)
                        .animation(reducesMotion ? nil : .easeOut(duration: 0.15), value: configuration.isOn)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .onHover { isHovered = $0 }
        }

        private var track: Color {
            if configuration.isOn { return isHovered ? Theme.fillHot : Theme.fill }
            return isHovered ? Theme.rowHot : Theme.pane
        }
    }
}

/// 提示字用輔助色，才不會像已經填好的內容。
func hintText(_ text: String) -> Text {
    Text(text).foregroundColor(Theme.muted.opacity(0.85))
}

extension View {
    func brandButton(_ kind: BrandButtonStyle.Kind = .secondary) -> some View {
        buttonStyle(BrandButtonStyle(kind: kind))
    }

    func card() -> some View {
        let shape = RoundedRectangle(cornerRadius: Theme.radius, style: .continuous)
        return background(Theme.field, in: shape).overlay { shape.strokeBorder(Theme.border) }
    }

    func fieldFrame(focused: Bool, failed: Bool = false) -> some View {
        modifier(FieldFrame(isFocused: focused, isFailed: failed))
    }
}

private struct FieldFrame: ViewModifier {
    let isFocused: Bool
    let isFailed: Bool
    @Environment(\.isEnabled) private var isEnabled
    @State private var isHovered = false

    func body(content: Content) -> some View {
        let shape = RoundedRectangle(cornerRadius: Theme.fieldRadius, style: .continuous)
        content
            .background(isEnabled ? Theme.field : Theme.pane, in: shape)
            .overlay { shape.strokeBorder(outline, lineWidth: isFocused ? 2 : 1) }
            .onHover { isHovered = $0 }
    }

    private var outline: Color {
        if isFailed { return Theme.danger }
        if isFocused { return Theme.brand }
        return isHovered ? Theme.edge : Theme.border
    }
}

struct SettingsPage<Content: View>: View {
    let title: String
    var notice: Notice?
    @ViewBuilder let content: Content

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                Text(title)
                    .font(Theme.heading)
                    .foregroundStyle(Theme.text)
                    .accessibilityAddTraits(.isHeader)
                content
            }
            .frame(maxWidth: 640, alignment: .leading)
            .padding(.horizontal, 32)
            .padding(.top, 12)
            .padding(.bottom, 20)
            .frame(maxWidth: .infinity, alignment: .topLeading)
        }
        .safeAreaInset(edge: .bottom, spacing: 0) {
            if let notice { NoticeBar(notice: notice) }
        }
        .background(Theme.back)
    }
}

struct SectionTitle: View {
    let text: String

    var body: some View {
        Text(text)
            .font(Theme.section)
            .foregroundStyle(Theme.muted)
            .padding(.top, 8)
            .accessibilityAddTraits(.isHeader)
    }
}

/// 卡片內的各列，中間以細線分隔。
struct CardRows<Item: Identifiable, Row: View>: View {
    let items: [Item]
    @ViewBuilder let row: (Item) -> Row

    var body: some View {
        VStack(spacing: 0) {
            ForEach(Array(items.enumerated()), id: \.element.id) { position, item in
                if position > 0 {
                    Rectangle().fill(Theme.border).frame(height: 1).padding(.leading, 16)
                }
                row(item)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 12)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        .card()
    }
}

struct NoticeBar: View {
    let notice: Notice

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Image(systemName: symbol)
                .foregroundStyle(color)
            Text(notice.text)
                .foregroundStyle(Theme.text)
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
        }
        .font(Theme.body)
        .padding(.horizontal, 20)
        .padding(.vertical, 12)
        .background(background)
        .overlay(alignment: .top) { Rectangle().fill(Theme.border).frame(height: 1) }
        .accessibilityElement(children: .combine)
    }

    private var symbol: String {
        switch notice {
        case .success: return "checkmark.circle.fill"
        case .info: return "info.circle.fill"
        case .failure: return "exclamationmark.triangle.fill"
        }
    }

    private var color: Color {
        switch notice {
        case .success: return Theme.ok
        case .info: return Theme.accent
        case .failure: return Theme.danger
        }
    }

    private var background: Color {
        switch notice {
        case .success: return Theme.pane
        case .info: return Theme.ask
        case .failure: return Theme.alert
        }
    }
}

struct Badge: View {
    let text: String
    var color = Theme.accent
    var fill = Theme.ask

    var body: some View {
        Text(text)
            .font(Theme.badge)
            .lineLimit(1)
            .foregroundStyle(color)
            .padding(.horizontal, 6)
            .padding(.vertical, 2)
            .background(fill, in: RoundedRectangle(cornerRadius: 4, style: .continuous))
    }
}

/// 句翎圖示，與 `assets/icon.svg` 相同比例。
struct BrandMark: View {
    var size: CGFloat

    var body: some View {
        RoundedRectangle(cornerRadius: size * 14 / 64, style: .continuous)
            .fill(Theme.brand)
            .frame(width: size, height: size)
            .overlay {
                Text("句")
                    .font(.system(size: size / 2, weight: .semibold))
                    .foregroundStyle(.white)
            }
            .accessibilityHidden(true)
    }
}
