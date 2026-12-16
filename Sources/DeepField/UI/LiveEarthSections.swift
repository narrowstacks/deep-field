import DeepFieldKit
import SwiftUI
import simd

/// Live Earth's place, time, live layers and night side, below its view controls. Earth from the
/// Moon shows them too, with the place only while its marker is on.
struct LiveEarthSections: View {
    @ObservedObject var store: ConfigStore
    var showsPlace = true
    @ObservedObject private var location = LocationProvider.shared

    private var frozenDate: Binding<Date> {
        Binding(get: { Date(timeIntervalSince1970: store.config.earthFrozenTime) },
                set: { store.config.earthFrozenTime = $0.timeIntervalSince1970.rounded() })
    }

    /// Only the toggle freezes at now: presets and other outside changes don't go through this
    /// setter, so they keep their date. One assignment, so the old date's clouds never download.
    private var freezeTime: Binding<Bool> {
        Binding(get: { store.config.earthFreezeTime },
                set: { on in
                    var c = store.config
                    if on && !c.earthFreezeTime { c.earthFrozenTime = Date().timeIntervalSince1970.rounded() }
                    c.earthFreezeTime = on
                    store.config = c
                })
    }

    var body: some View {
        if showsPlace { place }
        sections
    }

    @ViewBuilder private var place: some View {
        Section {
            Toggle(tr("mac-live-earth-sections-use-this-mac-s-location"), isOn: $store.config.homeFromDevice)
            if store.config.homeFromDevice {
                LabeledContent(tr("customize-location")) {
                    HStack {
                        Text(Self.coordinates(store.config.homeLatitude, store.config.homeLongitude))
                            .monospacedDigit().foregroundStyle(.secondary)
                        if location.updating { ProgressView().controlSize(.small) }
                        Button(tr("customize-location-update")) { location.request() }.disabled(location.updating)
                    }
                }
            } else {
                LabeledContent(tr("mac-live-earth-sections-latitude")) {
                    DegreesField(title: tr("mac-live-earth-sections-latitude"), value: $store.config.homeLatitude, kept: WallpaperConfig.keptLatitude)
                        .help(tr("mac-live-earth-sections-degrees-north-positive-90-to"))
                }
                LabeledContent(tr("mac-live-earth-sections-longitude")) {
                    DegreesField(title: tr("mac-live-earth-sections-longitude"), value: $store.config.homeLongitude, kept: WallpaperConfig.keptLongitude)
                        .help(tr("mac-live-earth-sections-degrees-east-positive-180-to"))
                }
            }
        } header: {
            GroupHeader(title: tr("customize-place"))
        } footer: {
            GroupFooter(location.problem ?? tr("customize-location-note"))
        }
    }

    @ViewBuilder private var sections: some View {
        Section {
            Toggle(tr("customize-freeze-time"), isOn: freezeTime)
            if store.config.earthFreezeTime {
                DatePicker(tr("customize-moment"), selection: frozenDate, displayedComponents: [.date, .hourAndMinute])
                LabeledContent("") {
                    Button(tr("customize-now")) { store.config.earthFrozenTime = Date().timeIntervalSince1970.rounded() }
                        .accessibilityLabel(tr("customize-now.label"))
                        .accessibilityInputLabels([tr("customize-now"), tr("customize-now.label")])   // the shown word first, for Voice Control
                }
            }
        } header: {
            GroupHeader(title: tr("customize-time"))
        } footer: {
            TimelineView(.periodic(from: .now, by: 60)) { _ in GroupFooter(Self.skyNote(store.config)) }
        }

        Section {
            Toggle(tr("control-earthClouds"), isOn: $store.config.earthClouds)
            SliderRow("earthCloudAmount", value: $store.config.earthCloudAmount)
            Toggle(tr("control-earthAurora"), isOn: $store.config.earthAurora)
            SliderRow("earthAuroraBrightness", value: $store.config.earthAuroraBrightness)
            SliderRow("earthAuroraSpeed", value: $store.config.earthAuroraSpeed)
        } header: {
            GroupHeader(title: tr("customize-live-data"))
        } footer: {
            TimelineView(.periodic(from: .now, by: 60)) { _ in GroupFooter(Self.feedNote(store.config)) }
        }

        Section {
            SliderRow("earthCityLights", value: $store.config.earthCityLights)
            SliderRow("earthMoonlight", value: $store.config.earthMoonlight)
        } header: {
            GroupHeader(title: tr("customize-night-side"))
        }
    }

    static func coordinates(_ lat: Double, _ lon: Double) -> String {
        String(format: "%.2f° %@, %.2f° %@", abs(lat), lat >= 0 ? "N" : "S", abs(lon), lon >= 0 ? "E" : "W")
    }

    /// Day or night at the place, and the Moon's phase, for the moment shown.
    static func skyNote(_ c: WallpaperConfig) -> String {
        let date = LiveEarthClock.date(c)
        let (sunUp, moonLit) = Core.sky(latitude: c.homeLatitude, longitude: c.homeLongitude, at: date)
        let place = sunUp > 0 ? tr("sky-note-sun-up", ["degrees": Int(sunUp.rounded())])
            : sunUp > -18 ? tr("sky-note-twilight") : tr("sky-note-night")
        let moon = Int((moonLit * 100).rounded())
        let when = c.earthFreezeTime ? tr("sky-note-frozen") : tr("sky-note-live")
        return tr("sky-note", ["when": when, "place": place, "moon": moon])
    }

    static func feedNote(_ c: WallpaperConfig) -> String {
        var parts: [String] = []
        for (feed, on, name) in [(LiveEarthFeeds.Feed.clouds, c.earthClouds, tr("mac-live-earth-sections-clouds")), (.aurora, c.earthAurora, tr("mac-live-earth-sections-aurora-forecast"))] where on {
            let s = LiveEarthFeeds.shared.status(feed)
            var text = s.fetched.map { tr("mac-feed-fetched", ["name": name, "ago": Self.ago($0)]) }
                ?? tr("mac-feed-built-in", ["name": name])
            if s.failed { text = tr("mac-feed-offline", ["note": text]) }
            parts.append(text)
        }
        return parts.isEmpty ? tr("customize-live-data-note") : parts.joined(separator: ". ") + "."
    }

    private static func ago(_ date: Date) -> String {
        let f = RelativeDateTimeFormatter()
        f.unitsStyle = .full
        return f.localizedString(for: date, relativeTo: Date())
    }
}

/// A coordinate. The setting follows the typing, always in range; the text stays as typed until
/// Return or leaving the field, since showing the kept value sooner would break up "200.5".
private struct DegreesField: View {
    let title: String
    @Binding var value: Double
    let kept: (Double) -> Double

    /// The text being typed, shown while the setting still has the value it gave.
    @State private var draft: (text: String, value: Double)?
    @FocusState private var focused: Bool

    private static let format = FloatingPointFormatStyle<Double>.number.precision(.fractionLength(0...4))

    private var text: Binding<String> {
        Binding(get: {
            if let draft, draft.value == value { return draft.text }
            return value.formatted(Self.format)
        }, set: { new in
            // also called without a change, which mustn't round the setting to the digits shown
            guard new != self.text.wrappedValue else { return }
            var v = value
            if let typed = try? Self.format.parseStrategy.parse(new), typed.isFinite { v = kept(typed) }
            draft = (new, v)
            if v != value { value = v }
        })
    }

    var body: some View {
        TextField(title, text: text)
            .labelsHidden().multilineTextAlignment(.trailing).frame(width: 110)
            .focused($focused)
            .onSubmit { draft = nil }
            .onChange(of: focused) { if !focused { draft = nil } }
    }
}
