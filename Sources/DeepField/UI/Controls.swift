import AppKit
import DeepFieldKit
import SwiftUI

/// One of the core's sliders (`crates/core/src/sliders.rs`), by id: its title, range, value text, help
/// and whether it shows come from there; where it sits is the layout's. One the config can hide
/// needs `.sliderVisibility(for:)` on its form.
struct SliderRow: View {
    private let spec: UICatalog.Slider
    @Binding var value: Double
    @Environment(\.hiddenSliders) private var hidden

    init(_ id: String, value: Binding<Double>) {
        spec = UICatalog.shared.slider(id)
        _value = value
    }

    var body: some View {
        if !spec.conditional || hidden.shows(spec.id) {
            if let help = spec.help { row.help(help) } else { row }
        }
    }

    private var row: some View {
        let text = UICatalog.sliderText(spec.id, value)
        // The slider speaks for the whole row, so VoiceOver doesn't repeat the title and value. It's
        // the real one, since that is what takes keyboard focus.
        return LabeledContent {
            HStack {
                slider
                    .accessibilityLabel(spec.title)
                    .accessibilityValue(text)
                Text(text).monospacedDigit().frame(width: 56, alignment: .trailing).foregroundStyle(.secondary)
                    .accessibilityHidden(true)
            }
        } label: {
            Text(spec.title).accessibilityHidden(true)
        }
    }

    @ViewBuilder private var slider: some View {
        if let step = spec.step {
            Slider(value: $value, in: spec.lo...spec.hi, step: step)
        } else {
            Slider(value: $value, in: spec.lo...spec.hi)
        }
    }
}

/// The sliders a config hides, worked out once per form by the core.
struct HiddenSliders {
    private let ids: Set<String>?

    init(_ c: WallpaperConfig) { ids = UICatalog.hiddenSliders(c) }
    private init() { ids = nil }
    static let unknown = HiddenSliders()

    func shows(_ id: String) -> Bool {
        guard let ids else { fatalError("slider \(id) can be hidden, but its form has no .sliderVisibility(for:)") }
        return !ids.contains(id)
    }
}

private struct HiddenSlidersKey: EnvironmentKey {
    static let defaultValue = HiddenSliders.unknown
}

extension EnvironmentValues {
    var hiddenSliders: HiddenSliders {
        get { self[HiddenSlidersKey.self] }
        set { self[HiddenSlidersKey.self] = newValue }
    }
}

extension View {
    /// Shows and hides the sliders inside as the config asks.
    func sliderVisibility(for c: WallpaperConfig) -> some View {
        environment(\.hiddenSliders, HiddenSliders(c))
    }
}

/// A frequency picker stacked under its title, so the segments fit the inspector's width.
struct FrequencyRow: View {
    let title: String
    @Binding var value: Frequency
    var demo: (() -> Void)?

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text(title).accessibilityHidden(true)   // the picker says it
                Spacer()
                if let demo {
                    // Voice Control goes by the shown words first; the event tells the buttons apart
                    DemoButton(title: tr("customize-show-me"), action: demo).accessibilityLabel(tr("customize-show-me-for", ["title": title]))
                        .accessibilityInputLabels([tr("customize-show-me"), tr("mac-show-me-input", ["title": title])])
                }
            }
            Picker(title, selection: $value) {
                ForEach(Frequency.allCases) { Text($0.title).tag($0) }
            }
            .pickerStyle(.segmented)
            .labelsHidden()
        }
    }
}

struct DemoButton: View {
    let title: String
    let action: () -> Void

    var body: some View {
        Button(title, action: action)
            .buttonStyle(.bordered)
            .controlSize(.small)
    }
}

/// Buttons that start a scene's events now, two to a row.
struct DemoGrid: View {
    @ObservedObject var store: ConfigStore
    let demos: [(String, EventSchedule.Kind)]

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(tr("customize-show-me-heading")).foregroundStyle(.secondary).accessibilityHidden(true)   // each button says it
            LazyVGrid(columns: [GridItem(.flexible(), spacing: 6), GridItem(.flexible(), spacing: 6)],
                      alignment: .leading, spacing: 6) {
                ForEach(demos, id: \.1.id) { title, kind in
                    DemoButton(title: title) {
                        store.demo(kind)
                        StageStatus.shared.flash(tr("customize-demo-started", ["name": String(title.prefix(1)) + title.dropFirst().lowercased()]))
                    }
                        .accessibilityLabel(tr("customize-show-me-for", ["title": title]))
                        .accessibilityInputLabels([title, tr("mac-show-me-input", ["title": title])])   // the shown title first, for Voice Control
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
            }
        }
    }
}

struct StarPicker: View {
    let title: String
    @Binding var star: StarType
    var body: some View {
        Picker(title, selection: $star) {
            ForEach(StarType.allCases) { s in
                Label { Text(s.title) } icon: { Image(nsImage: Self.dot(s.color.nsColor)) }
                    .tag(s)
            }
        }
    }

    /// A colored dot as a bitmap: popup menus draw images but not SwiftUI shapes, and a
    /// non-template image keeps its color there.
    private static func dot(_ color: NSColor) -> NSImage {
        let image = NSImage(size: NSSize(width: 8, height: 8), flipped: false) { rect in
            color.setFill()
            NSBezierPath(ovalIn: rect).fill()
            return true
        }
        image.isTemplate = false
        return image
    }
}

extension RGB {
    var nsColor: NSColor { NSColor(srgbRed: CGFloat(r), green: CGFloat(g), blue: CGFloat(b), alpha: 1) }
    init(_ color: NSColor) {
        let c = color.usingColorSpace(.sRGB) ?? color
        self.init(Float(c.redComponent), Float(c.greenComponent), Float(c.blueComponent))
    }
}

extension ConfigStore {
    /// A color picker binding for an RGB setting.
    func color(_ kp: WritableKeyPath<WallpaperConfig, RGB>) -> Binding<Color> {
        Binding(get: { Color(nsColor: self.config[keyPath: kp].nsColor) },
                set: { self.config[keyPath: kp] = RGB(NSColor($0)) })
    }
}
