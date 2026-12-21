import SwiftUI

extension Color {
    init(hex: UInt32) {
        self.init(
            red: Double((hex >> 16) & 0xff) / 255,
            green: Double((hex >> 8) & 0xff) / 255,
            blue: Double(hex & 0xff) / 255)
    }
}

/// The OxiBoot palette: deep navy surfaces with ember-orange accents.
enum Theme {
    static let bgTop = Color(hex: 0x12192d)
    static let bgBottom = Color(hex: 0x0a0e1a)
    static let cardTop = Color(hex: 0x1b233c)
    static let cardBottom = Color(hex: 0x12182b)
    static let field = Color(hex: 0x151c31)
    static let fieldHi = Color(hex: 0x1e2742)
    static let track = Color(hex: 0x0f1424)
    static let edge = Color(hex: 0x2c3655)
    static let edgeHi = Color(hex: 0x414d72)
    static let text = Color(hex: 0xecf0f8)
    static let muted = Color(hex: 0xa3aec4)
    static let orange = Color(hex: 0xf0741e)
    static let orangeHi = Color(hex: 0xff923a)
    static let orangeLo = Color(hex: 0xd95a0c)
    static let ok = Color(hex: 0x4cd17a)
    static let warn = Color(hex: 0xf2c14e)
    static let danger = Color(hex: 0xf06a60)
}

struct Card<Content: View>: View {
    let content: Content
    init(@ViewBuilder _ content: () -> Content) { self.content = content() }

    var body: some View {
        content
            .padding(18)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(
                LinearGradient(colors: [Theme.cardTop, Theme.cardBottom], startPoint: .top, endPoint: .bottom),
                in: RoundedRectangle(cornerRadius: 16))
            .overlay(RoundedRectangle(cornerRadius: 16).stroke(Theme.edge, lineWidth: 1))
    }
}

struct StepTitle: View {
    let number: Int
    let title: String
    var hint: String = ""

    var body: some View {
        HStack(spacing: 12) {
            ZStack {
                Circle().fill(Theme.orange.opacity(0.16)).frame(width: 36, height: 36)
                Circle().fill(Color(hex: 0x6e3110)).frame(width: 31, height: 31)
                Circle().stroke(Theme.orange, lineWidth: 2).frame(width: 30, height: 30)
                Text("\(number)").font(.system(size: 15, weight: .bold)).foregroundColor(.white)
            }
            Text(title).font(.system(size: 19, weight: .bold))
            if !hint.isEmpty { Text(hint).font(.system(size: 12.5)).foregroundColor(Theme.muted) }
        }
    }
}

struct Chip: View {
    let text: String
    var color: Color = Theme.muted
    var symbol: String?

    var body: some View {
        HStack(spacing: 6) {
            if let symbol { Image(systemName: symbol).font(.system(size: 12, weight: .bold)) }
            Text(text).font(.system(size: 13.5))
        }
        .foregroundColor(color)
        .padding(.horizontal, 12)
        .padding(.vertical, 5)
        .background(color.opacity(0.16), in: Capsule())
        .overlay(Capsule().stroke(color.opacity(0.55), lineWidth: 1))
    }
}

struct OxiButtonStyle: ButtonStyle {
    enum Kind { case primary, accent, plain }
    let kind: Kind
    @Environment(\.isEnabled) private var isEnabled

    func makeBody(configuration: Configuration) -> some View {
        let hot = configuration.isPressed
        configuration.label
            .font(.system(size: 15.5, weight: kind == .primary ? .bold : .regular))
            .foregroundColor(isEnabled ? .white : Theme.muted)
            .padding(.horizontal, 20)
            .frame(minHeight: 42)
            .background(background(hot: hot), in: RoundedRectangle(cornerRadius: 12))
            .overlay(RoundedRectangle(cornerRadius: 12).stroke(stroke, lineWidth: kind == .accent ? 1.5 : 1))
            .opacity(isEnabled ? 1 : 0.6)
    }

    private func background(hot: Bool) -> LinearGradient {
        switch kind {
        case .primary:
            return LinearGradient(colors: hot ? [Theme.orange, Theme.orangeLo] : [Theme.orangeHi.opacity(0.95), Theme.orangeLo],
                                  startPoint: .top, endPoint: .bottom)
        case .accent:
            return LinearGradient(colors: [Color(hex: hot ? 0x723a14 : 0x5c2f12), Color(hex: 0x3a1f10)], startPoint: .top, endPoint: .bottom)
        case .plain:
            return LinearGradient(colors: [hot ? Theme.fieldHi : Theme.field, Theme.track], startPoint: .top, endPoint: .bottom)
        }
    }

    private var stroke: Color {
        switch kind {
        case .primary: return Theme.orangeHi.opacity(0.6)
        case .accent: return Theme.orange
        case .plain: return Theme.edge
        }
    }
}

struct OxiCheckStyle: ToggleStyle {
    func makeBody(configuration: Configuration) -> some View {
        Button { configuration.isOn.toggle() } label: {
            HStack(spacing: 12) {
                ZStack {
                    RoundedRectangle(cornerRadius: 6)
                        .fill(configuration.isOn
                              ? AnyShapeStyle(LinearGradient(colors: [Theme.orangeHi, Theme.orangeLo], startPoint: .top, endPoint: .bottom))
                              : AnyShapeStyle(Theme.field))
                    RoundedRectangle(cornerRadius: 6).stroke(configuration.isOn ? Theme.orange : Theme.edgeHi, lineWidth: 1)
                    if configuration.isOn {
                        Image(systemName: "checkmark").font(.system(size: 12, weight: .heavy)).foregroundColor(.white)
                    }
                }
                .frame(width: 22, height: 22)
                configuration.label.foregroundColor(Theme.text)
            }
        }
        .buttonStyle(.plain)
    }
}

struct FieldBox: ViewModifier {
    func body(content: Content) -> some View {
        content
            .padding(.horizontal, 12)
            .frame(minHeight: 38)
            .background(Theme.field, in: RoundedRectangle(cornerRadius: 12))
            .overlay(RoundedRectangle(cornerRadius: 12).stroke(Theme.edgeHi, lineWidth: 1))
    }
}

extension View {
    func fieldBox() -> some View { modifier(FieldBox()) }
}
